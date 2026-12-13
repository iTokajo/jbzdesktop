#![cfg_attr(windows, windows_subsystem = "windows")]
//! jbzdesktop: an unofficial native desktop app for https://jbzd.com.pl.
//!
//! Threading model (from the desktopify-anything reference apps):
//! - The UI thread owns `App` (Rc/RefCell, no locks) and every Slint object.
//! - Network and disk work runs on `std::thread`s with an `Arc<Ctx>`, and
//!   hands results back with `with_app`, which runs on the UI thread.
//! - Every navigation bumps `epoch` (the post pane has `pane_epoch`); results
//!   for an older generation are dropped.

mod api;
mod config;
mod demo;
mod model;
mod mpv;
mod thumbs;

use config::Config;
use model::{Category, Comment, Comments, Feed, Media, Post, PostDetail, Route};
use slint::{Color, ComponentHandle, Image, Model, ModelRc, SharedString, VecModel};
use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::rc::Rc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

slint::include_modules!();

/// Thread-safe context shared with background jobs.
pub struct Ctx {
    api: api::Client,
    thumbs: thumbs::Loader,
    config: Mutex<Config>,
}

/// One entry of the back stack. Loaded posts stay cached, so going back is instant.
struct View {
    route: Route,
    feed: Option<Feed>,
}

/// The post pane's state.
struct Pane {
    post: Post,
    detail: Option<PostDetail>,
    sort: String,
    comments: Option<Comments>,
    /// Comments in display order (replies after their parent), with depth.
    flat: Vec<(Comment, i32)>,
    error: String,
}

/// What a sidebar entry opens.
#[derive(Clone)]
struct SideEntry {
    route: Route,
    slug: String,
    level: i32,
    has_children: bool,
}

struct App {
    ui: slint::Weak<AppWindow>,
    ctx: Arc<Ctx>,
    stack: RefCell<Vec<View>>,
    epoch: Cell<u64>,
    loading_more: Cell<bool>,
    rows: RefCell<Rc<VecModel<RowData>>>,
    /// For each loaded post (by index): its row position and media model.
    post_rows: RefCell<Vec<(usize, Rc<VecModel<MediaData>>)>>,
    images: RefCell<HashMap<(String, u32, u32), Image>>,
    /// Posts whose images are currently loaded (by index).
    loaded: RefCell<std::collections::HashSet<usize>>,
    filters: RefCell<api::Filters>,
    side: RefCell<Vec<SideEntry>>,
    /// The Działy menu: from the last loaded page (longer when signed in).
    categories: RefCell<Vec<Category>>,
    pane: RefCell<Option<Pane>>,
    pane_epoch: Cell<u64>,
    pane_rows: Rc<VecModel<PaneRow>>,
    player: Option<mpv::Player>,
    /// (post index, media index, gif) of the playing video.
    playing: Cell<Option<(usize, usize, bool)>>,
    duration: Cell<f64>,
}

thread_local! {
    static APP: RefCell<Option<Rc<App>>> = const { RefCell::new(None) };
}

/// Runs `f` with the app on the UI thread. Safe to call from any thread.
fn with_app(f: impl FnOnce(&Rc<App>) + Send + 'static) {
    let _ = slint::invoke_from_event_loop(move || {
        if let Some(app) = APP.with(|a| a.borrow().clone()) {
            f(&app);
        }
    });
}

const MAX_STACK: usize = 30;
const MEDIA_WIDTH: f32 = 600.0;
const MAX_MEDIA_HEIGHT: f32 = 1600.0;
const PRESETS: [&str; 5] = ["6h", "12h", "24h", "48h", "7d"];

/// Avatar tile colours (the feed has no authors; tiles are keyed by post id).
const TILE_COLORS: [u32; 8] = [0x6a4c93, 0x2d6a4f, 0x7a3e3e, 0x355c7d, 0x8a6a3e, 0x505a6e, 0x6e4a5a, 0x3e6e6a];

fn rgb(hex: u32) -> Color {
    Color::from_rgb_u8((hex >> 16) as u8, (hex >> 8) as u8, hex as u8)
}

/// "#8BD82B" → Color; the site's nick colours.
fn parse_color(s: &str, fallback: Color) -> Color {
    let h = s.trim_start_matches('#');
    match (h.len(), u32::from_str_radix(h, 16)) {
        (6, Ok(v)) => rgb(v),
        (3, Ok(v)) => rgb(((v >> 8) & 0xf) * 0x110000 | ((v >> 4) & 0xf) * 0x1100 | (v & 0xf) * 0x11),
        _ => fallback,
    }
}

fn letter(s: &str) -> String {
    s.chars().find(|c| c.is_alphanumeric()).map(|c| c.to_uppercase().to_string()).unwrap_or_default()
}

fn tile_color(id: &str) -> Color {
    let n: usize = id.bytes().map(|b| b as usize).sum();
    rgb(TILE_COLORS[n % TILE_COLORS.len()])
}

fn format_score(n: i64) -> String {
    if n > 0 { format!("+{n}") } else { n.to_string() }
}

fn clock(secs: f64) -> String {
    let s = secs.max(0.0) as u64;
    format!("{}:{:02}", s / 60, s % 60)
}

/// A `demo:<hex>:<caption>` placeholder's caption, or "".
fn demo_caption(url: &str) -> Option<String> {
    url.strip_prefix("demo:").map(|rest| rest.split_once(':').map(|(_, c)| c.to_string()).unwrap_or_default())
}

/// A `demo:<hex>:<caption>` placeholder's colour.
fn demo_tint(url: &str) -> Option<Color> {
    let hex = url.strip_prefix("demo:")?.split(':').next()?;
    u32::from_str_radix(hex, 16).ok().filter(|_| hex.len() == 6).map(rgb)
}

fn media_data(m: &Media, index: usize) -> MediaData {
    let tint = demo_tint(media_image(m));
    let base = MediaData { index: index as i32, tint: tint.unwrap_or_default(), has_tint: tint.is_some(), ..Default::default() };
    match m {
        Media::Image { url, width, height } => {
            let aspect = if *width > 0 && *height > 0 { *height as f32 / *width as f32 } else { 0.75 };
            MediaData {
                kind: 0,
                aspect,
                collapsed: aspect * MEDIA_WIDTH > MAX_MEDIA_HEIGHT,
                text: demo_caption(url).unwrap_or_default().into(),
                ..base
            }
        }
        Media::Video { poster, width, height, gif, .. } => MediaData {
            kind: if *gif { 2 } else { 1 },
            aspect: if *width > 0 && *height > 0 { *height as f32 / *width as f32 } else { 0.0 },
            badge: if *gif { "GIF".into() } else { "WIDEO".into() },
            text: demo_caption(poster).unwrap_or_else(|| if *gif { "GIF".into() } else { String::new() }).into(),
            ..base
        },
        Media::Embed { width, height, poster, .. } => MediaData {
            kind: 3,
            aspect: (*height as f32 / (*width).max(1) as f32).clamp(0.3, 2.0),
            badge: "YouTube".into(),
            text: demo_caption(poster).unwrap_or_default().into(),
            ..base
        },
        Media::Text { text, red, large } => MediaData { kind: 4, text: text.into(), red: *red, large: *large, ..base },
    }
}

/// The image URL to show for a media element ("" = none).
fn media_image(m: &Media) -> &str {
    match m {
        Media::Image { url, .. } => url,
        Media::Video { poster, .. } | Media::Embed { poster, .. } => poster,
        Media::Text { .. } => "",
    }
}

fn post_data(p: &Post, index: usize, media: ModelRc<MediaData>, selected: bool) -> PostData {
    PostData {
        index: index as i32,
        title: p.title.as_str().into(),
        cat: p.category.as_ref().map(|c| c.0.as_str()).unwrap_or("").into(),
        subcat: p.subcategory.as_ref().map(|c| c.0.as_str()).unwrap_or("").into(),
        time: p.time_ago.as_str().into(),
        comments: p.comments as i32,
        score: format_score(p.score).into(),
        wyp: p.coins.wyp as i32,
        gold: p.coins.gold as i32,
        silver: p.coins.silver as i32,
        stone: p.coins.stone as i32,
        letter: letter(p.author.as_ref().map(|a| a.name.as_str()).unwrap_or(&p.title)).into(),
        avatar_color: tile_color(&p.id),
        media,
        selected,
    }
}

fn row(kind: i32) -> RowData {
    RowData { kind, ..Default::default() }
}

fn message_row(text: &str, retry: bool) -> RowData {
    RowData { kind: 5, title: text.into(), retry, ..Default::default() }
}

fn chips(items: impl Iterator<Item = ChipData>) -> ModelRc<ChipData> {
    ModelRc::new(VecModel::from(items.collect::<Vec<_>>()))
}

impl App {
    fn ui(&self) -> AppWindow {
        self.ui.upgrade().expect("window alive")
    }

    fn scale(&self) -> f32 {
        self.ui().window().scale_factor()
    }

    fn current_route(&self) -> Option<Route> {
        self.stack.borrow().last().map(|v| v.route.clone())
    }

    fn save_config(&self) {
        let mut c = self.ctx.config.lock().unwrap();
        c.types = self.filters.borrow().types.clone();
        c.hide_politics = self.filters.borrow().hide_politics;
        c.save();
    }

    // ------------------------------------------------------------ navigation

    /// Starts a new stack (top tabs and the sidebar).
    fn go(self: &Rc<Self>, route: Route) {
        self.stack.borrow_mut().clear();
        if let Some(tab) = match &route {
            Route::Main => Some(0),
            Route::Queue => Some(1),
            Route::Top(_) => Some(2),
            _ => None,
        } {
            self.ctx.config.lock().unwrap().start_tab = tab;
        }
        self.push(route);
    }

    fn push(self: &Rc<Self>, route: Route) {
        {
            let mut stack = self.stack.borrow_mut();
            stack.push(View { route, feed: None });
            if stack.len() > MAX_STACK {
                stack.remove(0);
            }
        }
        self.show_top();
    }

    fn go_back(self: &Rc<Self>) {
        if self.stack.borrow().len() < 2 {
            return;
        }
        self.stack.borrow_mut().pop();
        self.show_top();
    }

    fn reload(self: &Rc<Self>) {
        if let Some(v) = self.stack.borrow_mut().last_mut() {
            v.feed = None;
        }
        self.show_top();
    }

    fn select_tab(self: &Rc<Self>, tab: i32) {
        let route = match tab {
            1 => Route::Queue,
            2 => Route::Top(self.ctx.config.lock().unwrap().top_preset.clone()),
            3 => Route::Random,
            _ => Route::Main,
        };
        self.go(route);
    }

    fn search(self: &Rc<Self>, q: String) {
        let q = q.trim().to_string();
        if !q.is_empty() {
            self.push(Route::Search(q));
        }
    }

    /// Updates the top bar, sidebar and filter chips for the current route.
    fn update_chrome(&self) {
        let ui = self.ui();
        let Some(route) = self.current_route() else { return };
        ui.set_page_title(route.title().into());
        ui.set_tab(match route {
            Route::Main => 0,
            Route::Queue => 1,
            Route::Top(_) => 2,
            Route::Random => 3,
            _ => -1,
        });
        ui.set_can_go_back(self.stack.borrow().len() > 1);
        let preset = match &route {
            Route::Top(p) => Some(p.clone()),
            _ => None,
        };
        ui.set_show_presets(preset.is_some());
        ui.set_show_filters(!matches!(route, Route::Search(_)));
        ui.set_presets(chips(PRESETS.iter().map(|p| ChipData {
            label: (*p).into(),
            on: preset.as_deref() == Some(*p),
            ..Default::default()
        })));
        let f = self.filters.borrow();
        let all = f.types.is_empty();
        ui.set_types(chips(api::TYPES.iter().map(|(label, v)| ChipData {
            label: (*label).into(),
            on: !all && f.types.iter().any(|t| t == v),
            ..Default::default()
        })));
        ui.set_hide_politics(f.hide_politics);
        drop(f);
        self.build_side();
    }

    fn build_side(&self) {
        let route = self.current_route();
        let expanded = self.ctx.config.lock().unwrap().expanded.clone();
        let hide = self.filters.borrow().hide_politics;
        let mut entries = vec![SideEntry { route: Route::Main, slug: String::new(), level: 0, has_children: false }];
        let mut items = vec![SideItem {
            label: "Wszystko".into(),
            selected: matches!(route, Some(Route::Main)),
            ..Default::default()
        }];
        let selected_slug = match &route {
            Some(Route::Category { slug, .. }) => slug.clone(),
            _ => String::new(),
        };
        for c in self.categories.borrow().iter() {
            let open = expanded.iter().any(|e| *e == c.slug);
            entries.push(SideEntry {
                route: Route::Category { slug: c.slug.clone(), name: c.name.clone() },
                slug: c.slug.clone(),
                level: 0,
                has_children: !c.subs.is_empty(),
            });
            items.push(SideItem {
                label: c.name.as_str().into(),
                level: 0,
                has_children: !c.subs.is_empty(),
                expanded: open,
                selected: selected_slug == c.slug,
                dimmed: hide && c.slug == "polityka",
                nsfw: c.nsfw,
            });
            if open {
                for (sub, ss) in &c.subs {
                    entries.push(SideEntry {
                        route: Route::Category { slug: ss.clone(), name: format!("{} › {sub}", c.name) },
                        slug: ss.clone(),
                        level: 1,
                        has_children: false,
                    });
                    items.push(SideItem {
                        label: sub.as_str().into(),
                        level: 1,
                        selected: selected_slug == *ss,
                        dimmed: hide && c.slug == "polityka",
                        ..Default::default()
                    });
                }
            }
        }
        *self.side.borrow_mut() = entries;
        self.ui().set_side(ModelRc::new(VecModel::from(items)));
    }

    /// Takes the Działy menu from a loaded page; it changes with sign-in
    /// (the +18 działy are only listed for signed-in users).
    fn update_categories(&self, cats: &[Category]) {
        if cats.is_empty() || *self.categories.borrow() == cats {
            return;
        }
        *self.categories.borrow_mut() = cats.to_vec();
        {
            let mut c = self.ctx.config.lock().unwrap();
            c.categories = cats.to_vec();
            c.save();
        }
        self.build_side();
    }

    /// "Dział › Poddział" for a slug, from the current menu.
    fn category_name(&self, slug: &str) -> Option<String> {
        for c in self.categories.borrow().iter() {
            if c.slug == slug {
                return Some(c.name.clone());
            }
            if let Some((sub, _)) = c.subs.iter().find(|(_, s)| s == slug) {
                return Some(format!("{} › {sub}", c.name));
            }
        }
        api::category_name(slug)
    }

    fn side_clicked(self: &Rc<Self>, i: usize) {
        let Some(e) = self.side.borrow().get(i).cloned() else { return };
        if e.has_children && e.level == 0 {
            let mut c = self.ctx.config.lock().unwrap();
            if !c.expanded.contains(&e.slug) {
                c.expanded.push(e.slug.clone());
            }
        }
        self.go(e.route);
    }

    fn side_toggle(self: &Rc<Self>, i: usize) {
        let Some(e) = self.side.borrow().get(i).cloned() else { return };
        {
            let mut c = self.ctx.config.lock().unwrap();
            if let Some(pos) = c.expanded.iter().position(|s| *s == e.slug) {
                c.expanded.remove(pos);
            } else {
                c.expanded.push(e.slug.clone());
            }
        }
        self.build_side();
    }

    fn set_preset(self: &Rc<Self>, i: usize) {
        let Some(p) = PRESETS.get(i) else { return };
        self.ctx.config.lock().unwrap().top_preset = p.to_string();
        if let Some(v) = self.stack.borrow_mut().last_mut() {
            v.route = Route::Top(p.to_string());
            v.feed = None;
        }
        self.show_top();
    }

    fn toggle_type(self: &Rc<Self>, i: usize) {
        let Some((_, value)) = api::TYPES.get(i) else { return };
        {
            let mut f = self.filters.borrow_mut();
            // No chip on = everything; clicking chips narrows to those types.
            if let Some(pos) = f.types.iter().position(|t| t == value) {
                f.types.remove(pos);
            } else {
                f.types.push(value.to_string());
                if f.types.len() == api::TYPES.len() {
                    f.types.clear();
                }
            }
        }
        self.save_config();
        self.reload();
    }

    fn toggle_politics(self: &Rc<Self>) {
        {
            let mut f = self.filters.borrow_mut();
            f.hide_politics = !f.hide_politics;
        }
        self.save_config();
        self.reload();
    }

    // ------------------------------------------------------------ feed loading

    fn show_top(self: &Rc<Self>) {
        self.stop_video();
        self.epoch.set(self.epoch.get() + 1);
        self.loading_more.set(false);
        self.update_chrome();
        let ui = self.ui();
        ui.invoke_scroll_to_top();
        let (route, cached) = {
            let stack = self.stack.borrow();
            let Some(v) = stack.last() else { return };
            (v.route.clone(), v.feed.is_some())
        };
        if cached {
            ui.set_loading(false);
            self.render();
            return;
        }
        ui.set_loading(true);
        self.set_rows(vec![row(6)]);
        let (ctx, epoch, filters) = (self.ctx.clone(), self.epoch.get(), self.filters.borrow().clone());
        std::thread::spawn(move || {
            let result = ctx.api.feed(&route, None, &filters);
            with_app(move |app| app.feed_loaded(epoch, result));
        });
    }

    fn feed_loaded(self: &Rc<Self>, epoch: u64, result: anyhow::Result<Feed>) {
        if epoch != self.epoch.get() {
            return;
        }
        self.ui().set_loading(false);
        self.remember_session();
        match result {
            Ok(feed) => {
                self.update_categories(&feed.categories);
                if let Some(v) = self.stack.borrow_mut().last_mut() {
                    v.feed = Some(feed);
                }
                self.render();
            }
            Err(e) => {
                eprintln!("load failed: {e:#}");
                self.set_rows(vec![message_row(&format!("Nie udało się wczytać strony.\n{e}"), true)]);
            }
        }
    }

    fn load_more(self: &Rc<Self>) {
        if self.loading_more.get() || self.ui().get_loading() {
            return;
        }
        let (route, next) = {
            let stack = self.stack.borrow();
            let Some(v) = stack.last() else { return };
            let Some(next) = v.feed.as_ref().and_then(|f| f.next.clone()) else { return };
            (v.route.clone(), next)
        };
        self.loading_more.set(true);
        self.rows.borrow().push(row(6));
        let (ctx, epoch, filters) = (self.ctx.clone(), self.epoch.get(), self.filters.borrow().clone());
        std::thread::spawn(move || {
            let result = ctx.api.feed(&route, Some(&next), &filters);
            with_app(move |app| app.more_loaded(epoch, result));
        });
    }

    /// Appends the next part without rebuilding what is shown, so the
    /// scroll position stays put.
    fn more_loaded(self: &Rc<Self>, epoch: u64, result: anyhow::Result<Feed>) {
        if epoch != self.epoch.get() {
            return;
        }
        let rows = self.rows.borrow().clone();
        if rows.row_count() > 0 && rows.row_data(rows.row_count() - 1).is_some_and(|r| r.kind == 6) {
            rows.remove(rows.row_count() - 1);
        }
        let more = match result {
            Ok(f) => f,
            Err(e) => {
                eprintln!("load more failed: {e:#}");
                self.ui().set_status(format!("Nie udało się wczytać kolejnej strony: {e}").into());
                // Allow another try after a pause instead of hammering the site.
                let w = Rc::downgrade(self);
                slint::Timer::single_shot(Duration::from_secs(5), move || {
                    if let Some(a) = w.upgrade() {
                        a.loading_more.set(false);
                    }
                });
                return;
            }
        };
        self.loading_more.set(false);
        self.ui().set_status(SharedString::new());
        self.remember_session();
        let (start, new_posts, has_next) = {
            let mut stack = self.stack.borrow_mut();
            let Some(feed) = stack.last_mut().and_then(|v| v.feed.as_mut()) else { return };
            // Pages can overlap when new posts arrive meanwhile; skip duplicates.
            let known: std::collections::HashSet<String> = feed.posts.iter().map(|p| p.id.clone()).collect();
            let fresh: Vec<Post> = more.posts.into_iter().filter(|p| !known.contains(&p.id)).collect();
            let start = feed.posts.len();
            feed.posts.extend(fresh.iter().cloned());
            feed.next = more.next;
            (start, fresh, feed.next.is_some())
        };
        for (k, p) in new_posts.iter().enumerate() {
            self.add_post_row(start + k, p);
        }
        if !has_next {
            self.rows.borrow().push(row(7));
        }
    }

    // ------------------------------------------------------------ rendering

    fn set_rows(&self, rows: Vec<RowData>) {
        let model = Rc::new(VecModel::from(rows));
        self.ui().set_rows(ModelRc::from(model.clone()));
        *self.rows.borrow_mut() = model;
        self.post_rows.borrow_mut().clear();
        self.loaded.borrow_mut().clear();
    }

    fn render(self: &Rc<Self>) {
        self.set_rows(vec![]);
        let Some(feed) = self.stack.borrow().last().and_then(|v| v.feed.clone()) else { return };
        let rows = self.rows.borrow().clone();
        let searching = matches!(self.current_route(), Some(Route::Search(_)));
        if !feed.tags.is_empty() {
            rows.push(RowData { title: "TAGI".into(), ..row(0) });
            rows.push(RowData {
                chips: chips(feed.tags.iter().map(|t| ChipData { label: format!("#{}", t.name).into(), ..Default::default() })),
                ..row(11)
            });
        }
        if !feed.users.is_empty() {
            rows.push(RowData { title: "UŻYTKOWNICY".into(), ..row(0) });
            rows.push(RowData {
                chips: chips(feed.users.iter().map(|u| ChipData {
                    label: u.name.as_str().into(),
                    letter: letter(&u.name).into(),
                    color: parse_color(&u.color, rgb(0x555555)),
                    on: false,
                })),
                ..row(12)
            });
        }
        if searching && !feed.posts.is_empty() {
            rows.push(RowData { title: "OBRAZKI".into(), ..row(0) });
        }
        for (i, p) in feed.posts.iter().enumerate() {
            self.add_post_row(i, p);
        }
        if feed.posts.is_empty() {
            let msg = if searching { "Nic nie znaleziono." } else { "Nic tu nie ma." };
            rows.push(message_row(msg, false));
        } else if feed.next.is_none() {
            rows.push(row(7));
        }
    }

    fn add_post_row(self: &Rc<Self>, index: usize, p: &Post) {
        let media = Rc::new(VecModel::from(p.media.iter().enumerate().map(|(i, m)| media_data(m, i)).collect::<Vec<_>>()));
        let selected = self.pane.borrow().as_ref().is_some_and(|pane| pane.post.id == p.id);
        let rows = self.rows.borrow().clone();
        rows.push(RowData { post: post_data(p, index, ModelRc::from(media.clone()), selected), ..row(10) });
        {
            let mut pr = self.post_rows.borrow_mut();
            if pr.len() <= index {
                pr.resize(index + 1, (0, Rc::new(VecModel::default())));
            }
            pr[index] = (rows.row_count() - 1, media.clone());
        }
        // The first screens load right away; the rest when their rows appear
        // (`post_visible`), so a long scroll doesn't hold every image in memory.
        if index < 3 {
            self.load_post_images(index);
        }
    }

    fn load_post_images(self: &Rc<Self>, index: usize) {
        if !self.loaded.borrow_mut().insert(index) {
            return;
        }
        let Some(p) = self.post(index) else { return };
        let collapsed: Vec<bool> = {
            let pr = self.post_rows.borrow();
            let model = pr.get(index).map(|(_, m)| m.clone());
            (0..p.media.len()).map(|i| model.as_ref().and_then(|m| m.row_data(i)).is_none_or(|d| d.collapsed)).collect()
        };
        for (i, m) in p.media.iter().enumerate() {
            self.request_media_image(index, i, m, collapsed[i]);
        }
    }

    /// A post row was created by the list (it is on or near the screen): load
    /// images around it and drop the ones far away. They come back from the
    /// disk cache when scrolled to again.
    fn post_visible(self: &Rc<Self>, index: usize) {
        let n = self.post_rows.borrow().len();
        for i in index.saturating_sub(2)..(index + 4).min(n) {
            self.load_post_images(i);
        }
        let far: Vec<usize> = self.loaded.borrow().iter().copied().filter(|&i| i + 12 < index || i > index + 12).collect();
        for i in far {
            self.loaded.borrow_mut().remove(&i);
            let Some((_, model)) = self.post_rows.borrow().get(i).cloned() else { continue };
            for k in 0..model.row_count() {
                if let Some(mut d) = model.row_data(k)
                    && d.has_image
                {
                    d.image = Image::default();
                    d.has_image = false;
                    model.set_row_data(k, d);
                }
            }
        }
        // Decoded images for instant back navigation, within bounds.
        if self.images.borrow().len() > 120 {
            self.images.borrow_mut().clear();
        }
    }

    /// Loads a post image at the width it is shown at; very tall images
    /// only down to the collapse point until they are expanded.
    fn request_media_image(self: &Rc<Self>, post: usize, idx: usize, m: &Media, collapsed: bool) {
        let url = media_image(m).to_string();
        if url.is_empty() || url.starts_with("demo:") {
            return;
        }
        let aspect = match m {
            Media::Image { width, height, .. } | Media::Video { width, height, .. } | Media::Embed { width, height, .. }
                if *width > 0 && *height > 0 =>
            {
                *height as f32 / *width as f32
            }
            Media::Embed { .. } => 0.5625,
            _ => 0.75,
        };
        let s = self.scale();
        let w = MEDIA_WIDTH * s;
        let full = w * aspect;
        let h = if collapsed { full.min(MAX_MEDIA_HEIGHT * s) } else { full.min(16000.0) };
        self.load_image(url, (w as u32, h as u32), false, move |app, img| {
            let Some((_, model)) = app.post_rows.borrow().get(post).cloned() else { return };
            if let Some(mut d) = model.row_data(idx) {
                d.image = img;
                d.has_image = true;
                model.set_row_data(idx, d);
            }
        });
    }

    fn expand(self: &Rc<Self>, post: usize, idx: usize) {
        let Some((_, model)) = self.post_rows.borrow().get(post).cloned() else { return };
        if let Some(mut d) = model.row_data(idx) {
            d.collapsed = false;
            model.set_row_data(idx, d);
        }
        let m = self.post(post).and_then(|p| p.media.get(idx).cloned());
        if let Some(m) = m {
            self.loaded.borrow_mut().insert(post);
            self.request_media_image(post, idx, &m, false);
        }
    }

    /// Downloads (or takes from the cache) an image at `size` physical pixels.
    /// `pane` says whose lifetime the image belongs to (the post pane or the feed):
    /// a result is dropped when that one has moved on.
    fn load_image(self: &Rc<Self>, url: String, size: (u32, u32), pane: bool, done: impl FnOnce(&Rc<App>, Image) + 'static) {
        if let Some(img) = self.images.borrow().get(&(url.clone(), size.0, size.1)).cloned() {
            done(self, img);
            return;
        }
        let epoch = if pane { self.pane_epoch.get() } else { self.epoch.get() };
        // `done` holds Rc-based state and must stay on this thread: park it
        // in a thread-local slot and fetch it back by id on the UI thread.
        let id = PENDING.with(|p| {
            let mut p = p.borrow_mut();
            p.next += 1;
            let id = p.next;
            p.callbacks.insert(id, Box::new(done));
            id
        });
        self.ctx.thumbs.request(url.clone(), size.0, size.1, move |path| {
            with_app(move |app| {
                let cb = PENDING.with(|p| p.borrow_mut().callbacks.remove(&id));
                let now = if pane { app.pane_epoch.get() } else { app.epoch.get() };
                if epoch != now {
                    return;
                }
                let (Some(cb), Ok(img)) = (cb, Image::load_from_path(&path)) else { return };
                app.images.borrow_mut().insert((url, size.0, size.1), img.clone());
                cb(app, img);
            });
        });
    }

    fn post(&self, index: usize) -> Option<Post> {
        self.stack.borrow().last()?.feed.as_ref()?.posts.get(index).cloned()
    }

    fn set_post_selected(&self, id: &str, on: bool) {
        let feed_posts: Vec<usize> = {
            let stack = self.stack.borrow();
            let Some(feed) = stack.last().and_then(|v| v.feed.as_ref()) else { return };
            feed.posts.iter().enumerate().filter(|(_, p)| p.id == id).map(|(i, _)| i).collect()
        };
        let rows = self.rows.borrow().clone();
        for i in feed_posts {
            let Some((pos, _)) = self.post_rows.borrow().get(i).cloned() else { continue };
            if let Some(mut r) = rows.row_data(pos) {
                r.post.selected = on;
                rows.set_row_data(pos, r);
            }
        }
    }

    // ------------------------------------------------------------ links

    fn open_cat(self: &Rc<Self>, post: usize, which: i32) {
        let Some(p) = self.post(post) else { return };
        let c = if which == 0 { p.category } else { p.subcategory };
        if let Some((name, slug)) = c {
            let name = self.category_name(&slug).unwrap_or(name);
            self.push(Route::Category { slug, name });
        }
    }

    fn chip(self: &Rc<Self>, kind: i32, i: usize) {
        let Some(feed) = self.stack.borrow().last().and_then(|v| v.feed.clone()) else { return };
        match kind {
            11 => {
                if let Some(t) = feed.tags.get(i) {
                    self.push(Route::Tag { id: t.id.clone(), slug: t.slug.clone(), name: t.name.clone() });
                }
            }
            12 => {
                if let Some(u) = feed.users.get(i) {
                    self.push(Route::User { slug: u.slug.clone(), name: u.name.clone() });
                }
            }
            _ => {}
        }
    }

    fn vote(self: &Rc<Self>, _post: usize) {
        let ui = self.ui();
        if !ui.get_signed_in() {
            ui.set_signin_error("Zaloguj się, aby plusować.".into());
            ui.set_signin_step(1);
        } else {
            ui.set_status("Plusowanie będzie w następnej wersji (M2).".into());
        }
    }

    // ------------------------------------------------------------ post pane

    fn open_post(self: &Rc<Self>, index: usize) {
        let Some(post) = self.post(index) else { return };
        if let Some(old) = self.pane.borrow().as_ref().map(|p| p.post.id.clone()) {
            self.set_post_selected(&old, false);
        }
        self.set_post_selected(&post.id, true);
        let sort = self.pane.borrow().as_ref().map(|p| p.sort.clone()).unwrap_or_else(|| "best".into());
        *self.pane.borrow_mut() =
            Some(Pane { post: post.clone(), detail: None, sort, comments: None, flat: Vec::new(), error: String::new() });
        self.ui().set_pane_open(true);
        self.pane_epoch.set(self.pane_epoch.get() + 1);
        self.render_pane();
        let (ctx, pe) = (self.ctx.clone(), self.pane_epoch.get());
        let url = post.url.clone();
        std::thread::spawn(move || {
            let d = ctx.api.post(&url);
            with_app(move |app| app.detail_loaded(pe, d));
        });
        self.load_comments(1);
    }

    fn load_comments(self: &Rc<Self>, page: u32) {
        let Some((id, sort)) = self.pane.borrow().as_ref().map(|p| (p.post.id.clone(), p.sort.clone())) else { return };
        let (ctx, pe) = (self.ctx.clone(), self.pane_epoch.get());
        std::thread::spawn(move || {
            let c = ctx.api.comments(&id, &sort, page);
            with_app(move |app| app.comments_loaded(pe, page, c));
        });
    }

    fn detail_loaded(self: &Rc<Self>, pe: u64, d: anyhow::Result<PostDetail>) {
        if pe != self.pane_epoch.get() {
            return;
        }
        match d {
            Ok(d) => {
                if let Some(p) = self.pane.borrow_mut().as_mut() {
                    p.detail = Some(d);
                }
            }
            Err(e) => eprintln!("post page: {e:#}"),
        }
        self.render_pane();
    }

    fn comments_loaded(self: &Rc<Self>, pe: u64, page: u32, c: anyhow::Result<Comments>) {
        if pe != self.pane_epoch.get() {
            return;
        }
        self.remember_session();
        {
            let mut pane = self.pane.borrow_mut();
            let Some(p) = pane.as_mut() else { return };
            match c {
                Ok(c) => {
                    let mut flat = Vec::new();
                    fn walk(c: &Comment, depth: i32, out: &mut Vec<(Comment, i32)>) {
                        out.push((Comment { replies: Vec::new(), ..c.clone() }, depth));
                        for r in &c.replies {
                            walk(r, depth + 1, out);
                        }
                    }
                    for x in &c.items {
                        walk(x, 0, &mut flat);
                    }
                    if page > 1 {
                        p.flat.extend(flat);
                        if let Some(old) = p.comments.as_mut() {
                            old.next_page = c.next_page;
                        }
                    } else {
                        p.flat = flat;
                        p.comments = Some(c);
                    }
                    p.error.clear();
                }
                Err(e) => p.error = format!("Nie udało się wczytać komentarzy: {e}"),
            }
        }
        self.render_pane();
    }

    fn render_pane(self: &Rc<Self>) {
        let pane = self.pane.borrow();
        let Some(p) = pane.as_ref() else {
            self.pane_rows.set_vec(vec![]);
            return;
        };
        let post = p.detail.as_ref().map(|d| &d.post).unwrap_or(&p.post);
        let author = post.author.as_ref().or(p.post.author.as_ref());
        let mut meta: Vec<String> = Vec::new();
        if let Some(d) = &p.detail {
            meta.push(d.date.clone());
        } else if !p.post.time_ago.is_empty() {
            meta.push(p.post.time_ago.clone());
        }
        meta.push(format_score(p.post.score));
        if let Some((c, _)) = &p.post.category {
            meta.push(match &p.post.subcategory {
                Some((s, _)) => format!("{c} › {s}"),
                None => c.clone(),
            });
        }
        let mut rows = vec![PaneRow {
            kind: 0,
            title: p.post.title.as_str().into(),
            author: author.map(|a| a.name.as_str()).unwrap_or("").into(),
            author_color: parse_color(author.map(|a| a.color.as_str()).unwrap_or(""), rgb(0x8bd82b)),
            meta: format!("{}{}", if author.is_some() { "· " } else { "" }, meta.join(" · ")).into(),
            chips: chips(post.tags.iter().map(|t| ChipData { label: format!("#{}", t.name).into(), ..Default::default() })),
            index: -1,
            ..Default::default()
        }];
        let total = p.comments.as_ref().map(|c| c.total).unwrap_or(p.post.comments);
        rows.push(PaneRow { kind: 1, title: format!("{total} komentarzy").into(), index: -2, ..Default::default() });
        if !p.error.is_empty() {
            rows.push(PaneRow { kind: 3, title: p.error.as_str().into(), index: -3, ..Default::default() });
        } else if p.comments.is_none() {
            rows.push(PaneRow { kind: 4, index: -3, ..Default::default() });
        } else if p.flat.is_empty() {
            rows.push(PaneRow { kind: 3, title: "Brak komentarzy. Bądź pierwszy (na stronie).".into(), index: -3, ..Default::default() });
        }
        for (i, (c, depth)) in p.flat.iter().enumerate() {
            let m = c.media.first();
            rows.push(PaneRow {
                kind: 2,
                author: c.user.name.as_str().into(),
                author_color: parse_color(&c.user.color, rgb(0xdddddd)),
                letter: letter(&c.user.name).into(),
                meta: c.time_ago.as_str().into(),
                text: if c.removed { "Komentarz usunięty".into() } else { c.text.as_str().into() },
                score: c.score.to_string().into(),
                depth: *depth,
                hidden: c.hidden,
                has_video: m.is_some_and(|m| !m.video.is_empty()),
                aspect: m.map(|m| if m.width > 0 { m.height as f32 / m.width as f32 } else { 0.5625 }).unwrap_or(0.5625).clamp(0.2, 1.5),
                index: i as i32,
                ..Default::default()
            });
        }
        if p.comments.as_ref().is_some_and(|c| c.next_page.is_some()) {
            rows.push(PaneRow { kind: 5, index: -4, ..Default::default() });
        }
        let images: Vec<(usize, String, bool)> = p
            .flat
            .iter()
            .enumerate()
            .flat_map(|(i, (c, _))| {
                let mut v = Vec::new();
                if !c.user.avatar.is_empty() {
                    v.push((i, c.user.avatar.clone(), true));
                }
                if let Some(m) = c.media.first()
                    && !m.image.is_empty()
                    && !m.image.starts_with("demo:")
                {
                    v.push((i, m.image.clone(), false));
                }
                v
            })
            .collect();
        let sort = p.sort.clone();
        drop(pane);
        let offset = rows.iter().take_while(|r| r.kind != 2).count();
        self.pane_rows.set_vec(rows);
        self.ui().set_pane_sort(sort.into());
        let s = self.scale();
        for (i, url, avatar) in images {
            let size = if avatar { ((30.0 * s) as u32, (30.0 * s) as u32) } else { ((260.0 * s) as u32, 0) };
            let size = if avatar {
                size
            } else {
                let a = self.pane_rows.row_data(offset + i).map(|r| r.aspect).unwrap_or(0.5625);
                (size.0, (260.0 * s * a) as u32)
            };
            self.load_image(url, size, true, move |app, img| {
                let pos = offset + i;
                if let Some(mut r) = app.pane_rows.row_data(pos)
                    && r.kind == 2
                    && r.index == i as i32
                {
                    if avatar {
                        r.avatar = img;
                        r.has_avatar = true;
                    } else {
                        r.image = img;
                        r.has_image = true;
                    }
                    app.pane_rows.set_row_data(pos, r);
                }
            });
        }
    }

    fn close_pane(self: &Rc<Self>) {
        if let Some(old) = self.pane.borrow_mut().take() {
            self.set_post_selected(&old.post.id, false);
        }
        self.pane_epoch.set(self.pane_epoch.get() + 1);
        self.pane_rows.set_vec(vec![]);
        self.ui().set_pane_open(false);
    }

    fn pane_sort(self: &Rc<Self>, sort: String) {
        {
            let mut pane = self.pane.borrow_mut();
            let Some(p) = pane.as_mut() else { return };
            if p.sort == sort {
                return;
            }
            p.sort = sort;
            p.comments = None;
            p.flat.clear();
        }
        self.pane_epoch.set(self.pane_epoch.get() + 1);
        self.render_pane();
        self.load_comments(1);
    }

    fn pane_more(self: &Rc<Self>) {
        let next = self.pane.borrow().as_ref().and_then(|p| p.comments.as_ref()?.next_page);
        if let Some(page) = next {
            if let Some(c) = self.pane.borrow_mut().as_mut().and_then(|p| p.comments.as_mut()) {
                c.next_page = None;
            }
            self.load_comments(page);
        }
    }

    fn pane_chip(self: &Rc<Self>, i: usize) {
        let tag = self.pane.borrow().as_ref().and_then(|p| {
            let post = p.detail.as_ref().map(|d| &d.post).unwrap_or(&p.post);
            post.tags.get(i).cloned()
        });
        if let Some(t) = tag {
            self.push(Route::Tag { id: t.id, slug: t.slug, name: t.name });
        }
    }

    fn pane_author(self: &Rc<Self>, index: i32) {
        let user = self.pane.borrow().as_ref().and_then(|p| {
            if index < 0 {
                p.detail.as_ref().and_then(|d| d.post.author.clone()).or_else(|| p.post.author.clone())
            } else {
                p.flat.get(index as usize).map(|(c, _)| c.user.clone())
            }
        });
        if let Some(u) = user
            && !u.slug.is_empty()
        {
            self.push(Route::User { slug: u.slug, name: u.name });
        }
    }

    fn pane_media(self: &Rc<Self>, index: i32) {
        let url = self.pane.borrow().as_ref().and_then(|p| {
            let m = p.flat.get(index as usize)?.0.media.first()?.clone();
            Some(if !m.video.is_empty() { m.video } else { m.image.replace("/small/", "/original/") })
        });
        if let Some(u) = url {
            open_url(&u);
        }
    }

    fn pane_web_url(&self) -> String {
        self.pane.borrow().as_ref().map(|p| p.post.url.clone()).unwrap_or_default()
    }

    // ------------------------------------------------------------ video

    fn media_clicked(self: &Rc<Self>, post: usize, idx: usize) {
        let Some(p) = self.post(post) else { return };
        let Some(m) = p.media.get(idx).cloned() else { return };
        match m {
            Media::Image { .. } | Media::Text { .. } => self.open_post(post),
            Media::Embed { url, .. } => open_url(&url),
            Media::Video { url, gif, .. } => {
                if let Some((pp, pm, _)) = self.playing.get()
                    && pp == post
                    && pm == idx
                {
                    if gif {
                        self.stop_video();
                    } else if let Some(pl) = &self.player {
                        pl.set_paused(!self.ui().global::<Playback>().get_paused());
                    }
                    return;
                }
                self.play(post, idx, &url, gif);
            }
        }
    }

    fn play(self: &Rc<Self>, post: usize, idx: usize, url: &str, gif: bool) {
        let ui = self.ui();
        let pb = ui.global::<Playback>();
        self.stop_video();
        pb.set_post(post as i32);
        pb.set_media(idx as i32);
        self.playing.set(Some((post, idx, gif)));
        if url.starts_with("demo:") {
            pb.set_error("Wideo z trybu demo: nie ma czego odtworzyć.".into());
            return;
        }
        let Some(player) = &self.player else {
            pb.set_error(if cfg!(target_os = "macos") { "Do odtwarzania potrzebna jest biblioteka libmpv (brew install mpv). Otwieram w przeglądarce." } else if cfg!(windows) { "Do odtwarzania potrzebny jest plik libmpv-2.dll obok programu. Otwieram w przeglądarce." } else { "Do odtwarzania potrzebna jest biblioteka libmpv (np. apt install libmpv2). Otwieram w przeglądarce." }.into());
            if let Some(p) = self.post(post) {
                open_url(&p.url);
            }
            return;
        };
        pb.set_buffering(true);
        pb.set_muted(gif);
        player.set("mute", if gif { "yes" } else { "no" });
        player.set("loop-file", if gif { "inf" } else { "no" });
        let s = self.scale();
        player.set_area((MEDIA_WIDTH * s) as u32, (MEDIA_WIDTH * s * 1.8) as u32);
        player.load(url, None, 0.0, false);
    }

    fn stop_video(&self) {
        if self.playing.take().is_some()
            && let Some(p) = &self.player
        {
            p.stop();
        }
        let ui = self.ui();
        let pb = ui.global::<Playback>();
        pb.set_post(-1);
        pb.set_media(-1);
        pb.set_has_frame(false);
        pb.set_frame(Image::default());
        pb.set_error(SharedString::new());
        pb.set_buffering(false);
        pb.set_paused(false);
        pb.set_progress(0.0);
        pb.set_time(SharedString::new());
        self.duration.set(0.0);
    }

    fn on_player_event(self: &Rc<Self>, ev: mpv::Event) {
        if self.playing.get().is_none() {
            return;
        }
        let ui = self.ui();
        let pb = ui.global::<Playback>();
        match ev {
            mpv::Event::Position(p) => {
                let d = self.duration.get();
                pb.set_time(format!("{} / {}", clock(p), clock(d)).into());
                if d > 0.0 {
                    pb.set_progress((p / d).clamp(0.0, 1.0) as f32);
                }
            }
            mpv::Event::Duration(d) => self.duration.set(d),
            mpv::Event::Paused(p) => pb.set_paused(p),
            mpv::Event::Buffering(b) => pb.set_buffering(b),
            mpv::Event::Loaded => pb.set_buffering(false),
            mpv::Event::Ended => {
                if !self.playing.get().is_some_and(|(_, _, gif)| gif) {
                    self.stop_video();
                }
            }
            mpv::Event::Error(e) => pb.set_error(format!("Nie udało się odtworzyć: {e}").into()),
        }
    }

    fn on_frame(self: &Rc<Self>, frame: mpv::Frame) {
        let Some((post, idx, _)) = self.playing.get() else { return };
        let (w, h) = (frame.width(), frame.height());
        let ui = self.ui();
        let pb = ui.global::<Playback>();
        // GIFs come without a size: take it from the first frame.
        if let Some((_, model)) = self.post_rows.borrow().get(post).cloned()
            && let Some(mut d) = model.row_data(idx)
            && d.aspect == 0.0
            && w > 0
        {
            d.aspect = h as f32 / w as f32;
            model.set_row_data(idx, d);
        }
        pb.set_frame(Image::from_rgba8(frame));
        pb.set_has_frame(true);
        pb.set_buffering(false);
    }

    // ------------------------------------------------------------ sign-in

    fn sign_in(self: &Rc<Self>, login: String, password: String) {
        let ui = self.ui();
        if login.trim().is_empty() || password.is_empty() {
            ui.set_signin_error("Wpisz login i hasło.".into());
            return;
        }
        ui.set_signin_busy(true);
        ui.set_signin_error(SharedString::new());
        let ctx = self.ctx.clone();
        std::thread::spawn(move || {
            let r = ctx.api.sign_in(login.trim(), &password);
            with_app(move |app| app.sign_in_result(r));
        });
    }

    fn verify_code(self: &Rc<Self>, code: String) {
        let ui = self.ui();
        ui.set_signin_busy(true);
        ui.set_signin_error(SharedString::new());
        let ctx = self.ctx.clone();
        std::thread::spawn(move || {
            let r = ctx.api.verify_code(&code);
            with_app(move |app| app.sign_in_result(r));
        });
    }

    fn sign_in_result(self: &Rc<Self>, r: anyhow::Result<api::SignIn>) {
        let ui = self.ui();
        ui.set_signin_busy(false);
        match r {
            Ok(api::SignIn::Done(name)) => {
                {
                    let mut c = self.ctx.config.lock().unwrap();
                    c.session.user_name = name.clone();
                    c.session.cookies = self.ctx.api.cookies();
                    c.save();
                }
                ui.invoke_clear_signin();
                ui.set_signin_step(0);
                ui.set_signin_error(SharedString::new());
                ui.set_signed_in(true);
                ui.set_user_name(name.into());
                self.reload();
            }
            Ok(api::SignIn::NeedCode) => {
                ui.set_signin_step(2);
                ui.set_signin_error(SharedString::new());
            }
            Ok(api::SignIn::ConfirmEmail) => ui.set_signin_error(
                "jbzd wysłało e-mail z potwierdzeniem logowania z nowego urządzenia. Kliknij link w mailu, potem zaloguj się ponownie.".into(),
            ),
            Err(e) => ui.set_signin_error(format!("{e:#}").into()),
        }
    }

    fn sign_out(self: &Rc<Self>) {
        let ctx = self.ctx.clone();
        std::thread::spawn(move || ctx.api.sign_out());
        {
            let mut c = self.ctx.config.lock().unwrap();
            c.session = Default::default();
            c.save();
        }
        let ui = self.ui();
        ui.set_signed_in(false);
        ui.set_user_name(SharedString::new());
        if matches!(self.current_route(), Some(Route::Random)) {
            self.go(Route::Main);
        } else {
            self.reload();
        }
    }

    /// Keeps the saved session cookies current (the site rotates them).
    fn remember_session(&self) {
        if !self.ui().get_signed_in() {
            return;
        }
        let now = self.ctx.api.cookies();
        let mut c = self.ctx.config.lock().unwrap();
        if c.session.cookies != now && !now.is_empty() {
            c.session.cookies = now;
            c.save();
        }
    }
}

/// Image callbacks waiting for the loader, kept on the UI thread.
#[derive(Default)]
struct Pending {
    next: u64,
    callbacks: HashMap<u64, Box<dyn FnOnce(&Rc<App>, Image)>>,
}

thread_local! {
    static PENDING: RefCell<Pending> = RefCell::new(Pending::default());
}

fn open_url(url: &str) {
    if url.is_empty() {
        return;
    }
    if let Err(e) = open::that_detached(url) {
        eprintln!("could not open {url}: {e}");
    }
}

fn usage() -> ! {
    println!(
        "jbzdesktop {}\n\nUsage: jbzdesktop [--demo]\n\n  --demo   sample data, no network or sign-in",
        env!("CARGO_PKG_VERSION")
    );
    std::process::exit(0)
}

fn main() -> anyhow::Result<()> {
    let mut demo = false;
    for arg in std::env::args().skip(1) {
        match arg.as_str() {
            "--demo" => demo = true,
            "--version" | "-V" => {
                println!("{}", env!("CARGO_PKG_VERSION"));
                return Ok(());
            }
            _ => usage(),
        }
    }

    let cfg = Config::load();
    let agent: ureq::Agent = ureq::Agent::config_builder()
        .timeout_connect(Some(Duration::from_secs(10)))
        .timeout_recv_body(Some(Duration::from_secs(30)))
        .user_agent(concat!("jbzdesktop/", env!("CARGO_PKG_VERSION")))
        .build()
        .into();

    #[cfg(target_os = "macos")]
    {
        use slint::winit_030::winit::platform::macos::WindowAttributesExtMacOS;
        slint::BackendSelector::new()
            .with_winit_window_attributes_hook(|a| {
                a.with_titlebar_transparent(true).with_fullsize_content_view(true).with_title_hidden(true)
            })
            .select()?;
    }

    let ui = AppWindow::new()?;
    ui.set_inline_titlebar(cfg!(target_os = "macos"));
    ui.set_app_version(env!("CARGO_PKG_VERSION").into());
    ui.set_site_url(api::SITE_URL.into());
    if let Some((w, h)) = cfg.window {
        ui.window().set_size(slint::LogicalSize::new(w, h));
    }
    if demo {
        ui.set_status("Tryb demo: przykładowe, wymyślone posty, bez sieci".into());
    }
    let signed_in = !demo && !cfg.session.cookies.is_empty();
    ui.set_signed_in(signed_in);
    ui.set_user_name(cfg.session.user_name.as_str().into());

    let cookies = if demo { Default::default() } else { cfg.session.cookies.clone() };
    let filters = api::Filters { types: cfg.types.clone(), hide_politics: cfg.hide_politics };
    let categories = if cfg.categories.is_empty() || demo { api::default_categories() } else { cfg.categories.clone() };
    let start = match cfg.start_tab {
        1 => Route::Queue,
        2 => Route::Top(cfg.top_preset.clone()),
        _ => Route::Main,
    };
    let ctx = Arc::new(Ctx {
        api: api::Client::new(agent.clone(), demo, cookies),
        thumbs: thumbs::Loader::new(agent, config::cache_dir().join("images")),
        config: Mutex::new(cfg),
    });

    // Video frames arrive on mpv's render thread; only the newest one is
    // handed to the UI, so a slow redraw never builds a backlog.
    let frame_slot: Arc<Mutex<Option<mpv::Frame>>> = Default::default();
    let frame_pending = Arc::new(AtomicBool::new(false));
    let player = {
        let (slot, pending) = (frame_slot.clone(), frame_pending.clone());
        mpv::Player::new(
            |ev| with_app(move |app| app.on_player_event(ev)),
            move |frame| {
                *slot.lock().unwrap() = Some(frame);
                if !pending.swap(true, Ordering::AcqRel) {
                    let (slot, pending) = (slot.clone(), pending.clone());
                    let _ = slint::invoke_from_event_loop(move || {
                        pending.store(false, Ordering::Release);
                        let Some(frame) = slot.lock().unwrap().take() else { return };
                        if let Some(app) = APP.with(|a| a.borrow().clone()) {
                            app.on_frame(frame);
                        }
                    });
                }
            },
        )
    };
    let player = match player {
        Ok(p) => Some(p),
        Err(e) => {
            eprintln!("video playback unavailable: {e:#}");
            None
        }
    };

    let pane_rows = Rc::new(VecModel::<PaneRow>::default());
    ui.set_pane_rows(ModelRc::from(pane_rows.clone()));
    let app = Rc::new(App {
        ui: ui.as_weak(),
        ctx,
        stack: RefCell::new(Vec::new()),
        epoch: Cell::new(0),
        loading_more: Cell::new(false),
        rows: RefCell::new(Rc::new(VecModel::default())),
        post_rows: RefCell::new(Vec::new()),
        images: RefCell::new(HashMap::new()),
        loaded: RefCell::new(Default::default()),
        filters: RefCell::new(filters),
        side: RefCell::new(Vec::new()),
        categories: RefCell::new(categories),
        pane: RefCell::new(None),
        pane_epoch: Cell::new(0),
        pane_rows,
        player,
        playing: Cell::new(None),
        duration: Cell::new(0.0),
    });
    APP.with(|a| *a.borrow_mut() = Some(app.clone()));

    macro_rules! cb {
        ($on:ident, |$app:ident $(, $arg:ident)*| $body:expr) => {{
            let w = Rc::downgrade(&app);
            ui.$on(move |$($arg),*| {
                if let Some($app) = w.upgrade() {
                    $body
                }
            });
        }};
    }
    cb!(on_select_tab, |a, i| a.select_tab(i));
    cb!(on_side_clicked, |a, i| a.side_clicked(i as usize));
    cb!(on_side_toggle, |a, i| a.side_toggle(i as usize));
    cb!(on_go_back, |a| a.go_back());
    cb!(on_reload, |a| a.reload());
    cb!(on_search, |a, q| a.search(q.to_string()));
    cb!(on_preset, |a, i| a.set_preset(i as usize));
    cb!(on_toggle_type, |a, i| a.toggle_type(i as usize));
    cb!(on_toggle_politics, |a| a.toggle_politics());
    cb!(on_load_more, |a| a.load_more());
    cb!(on_open_post, |a, i| a.open_post(i as usize));
    cb!(on_open_cat, |a, i, w| a.open_cat(i as usize, w));
    cb!(on_media_clicked, |a, p, m| a.media_clicked(p as usize, m as usize));
    cb!(on_expand, |a, p, m| a.expand(p as usize, m as usize));
    cb!(on_vote, |a, i| a.vote(i as usize));
    cb!(on_chip, |a, k, i| a.chip(k, i as usize));
    cb!(on_pane_chip, |a, _r, i| a.pane_chip(i as usize));
    cb!(on_pane_author, |a, i| a.pane_author(i));
    cb!(on_pane_sort_by, |a, s| a.pane_sort(s.to_string()));
    cb!(on_pane_more, |a| a.pane_more());
    cb!(on_pane_media, |a, i| a.pane_media(i));
    cb!(on_close_pane, |a| a.close_pane());
    cb!(on_open_in_browser, |a| open_url(&a.current_route().map(|r| api::feed_url(&r)).unwrap_or_default()));
    cb!(on_open_pane_in_browser, |a| open_url(&a.pane_web_url()));
    cb!(on_open_site, |_a| open_url(api::SITE_URL));
    cb!(on_sign_in, |a, l, p| a.sign_in(l.to_string(), p.to_string()));
    cb!(on_verify_code, |a, c| a.verify_code(c.to_string()));
    cb!(on_sign_out, |a| a.sign_out());
    cb!(on_post_visible, |a, i| a.post_visible(i as usize));
    cb!(on_toggle_maximize, |a| {
        use slint::winit_030::WinitWindowAccessor;
        let _ = a.ui().window().with_winit_window(|w| w.set_maximized(!w.is_maximized()));
    });
    cb!(on_drag_window, |a| {
        use slint::winit_030::WinitWindowAccessor;
        let _ = a.ui().window().with_winit_window(|w| w.drag_window());
    });
    {
        let pb = ui.global::<Playback>();
        let w = Rc::downgrade(&app);
        pb.on_toggle_pause(move || {
            if let Some(a) = w.upgrade()
                && let Some(p) = &a.player
            {
                p.set_paused(!a.ui().global::<Playback>().get_paused());
            }
        });
        let w = Rc::downgrade(&app);
        pb.on_toggle_mute(move || {
            if let Some(a) = w.upgrade()
                && let Some(p) = &a.player
            {
                let ui = a.ui();
                let pb = ui.global::<Playback>();
                let m = !pb.get_muted();
                pb.set_muted(m);
                p.set("mute", if m { "yes" } else { "no" });
            }
        });
        let w = Rc::downgrade(&app);
        pb.on_seek(move |f| {
            if let Some(a) = w.upgrade()
                && let Some(p) = &a.player
            {
                p.seek(a.duration.get() * f as f64);
            }
        });
        let w = Rc::downgrade(&app);
        pb.on_stop(move || {
            if let Some(a) = w.upgrade() {
                a.stop_video();
            }
        });
    }

    // Check a saved session in the background; drop it if the site forgot it.
    if signed_in {
        let ctx = app.ctx.clone();
        std::thread::spawn(move || {
            if let Ok(None) = ctx.api.whoami() {
                with_app(|app| {
                    let ui = app.ui();
                    ui.set_signed_in(false);
                    ui.set_user_name(SharedString::new());
                    ui.set_status("Sesja wygasła, zaloguj się ponownie.".into());
                    let mut c = app.ctx.config.lock().unwrap();
                    c.session = Default::default();
                    c.save();
                });
            }
        });
    }

    app.go(start);
    ui.run()?;

    {
        let size = ui.window().size().to_logical(ui.window().scale_factor());
        let mut c = app.ctx.config.lock().unwrap();
        c.window = Some((size.width, size.height));
        if ui.get_signed_in() {
            c.session.cookies = app.ctx.api.cookies();
        }
        c.save();
    }
    APP.with(|a| a.borrow_mut().take());
    Ok(())
}

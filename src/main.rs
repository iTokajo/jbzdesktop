#![cfg_attr(windows, windows_subsystem = "windows")]
//! jbzdesktop: a native desktop app for https://jbzd.com.pl.
//!
//! Threading model (from the reference apps; keep it):
//! - The UI thread owns `App` (Rc/RefCell, no locks) and every Slint object.
//! - Network and disk work runs on `std::thread`s with an `Arc<Ctx>`, and
//!   hands results back with `with_app`, which runs on the UI thread.
//! - Every navigation bumps `epoch`; results for an older generation are dropped,
//!   so a slow response never overwrites the page the user moved on to.

mod api;
mod config;
mod demo;
mod model;
mod thumbs;

use config::Config;
use model::{Layout, Page, Route};
use slint::{ComponentHandle, Image, Model, ModelRc, VecModel};
use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::rc::Rc;
use std::sync::{Arc, Mutex};
use std::time::Duration;

slint::include_modules!();

/// Thread-safe context shared with background jobs.
pub struct Ctx {
    api: api::Client,
    thumbs: thumbs::Loader,
    config: Mutex<Config>,
}

/// One entry of the back stack. Pages stay cached, so going back is instant.
struct View {
    route: Route,
    title: String,
    nav: i32,
    page: Option<Page>,
}

struct App {
    ui: slint::Weak<AppWindow>,
    ctx: Arc<Ctx>,
    stack: RefCell<Vec<View>>,
    epoch: Cell<u64>,
    loading_more: Cell<bool>,
    rows: RefCell<Rc<VecModel<RowData>>>,
    /// Item models of grid and shelf sections, by section index.
    section_models: RefCell<Vec<Option<Rc<VecModel<ItemData>>>>>,
    /// Decoded images by (url, width, height), so going back is instant.
    images: RefCell<HashMap<(String, u32, u32), Image>>,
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

const MAX_STACK: usize = 50;
/// Logical widths images are shown at (see Theme in ui/app.slint); heights follow the aspect.
const CARD_WIDTH: f32 = 260.0;
const LIST_HEIGHT: f32 = 90.0;
const HEADER_WIDTH: f32 = 480.0;
const DEFAULT_ASPECT: f32 = 9.0 / 16.0;

fn aspect(sec: &model::Section) -> f32 {
    if sec.image_aspect > 0.0 { sec.image_aspect } else { DEFAULT_ASPECT }
}

fn letter(title: &str) -> String {
    title.chars().find(|c| c.is_alphanumeric()).map(|c| c.to_uppercase().to_string()).unwrap_or_default()
}

fn item_data(it: &model::Item, index: usize) -> ItemData {
    ItemData {
        title: it.title.as_str().into(),
        subtitle: it.subtitle.as_str().into(),
        meta: it.meta.as_str().into(),
        badge: it.badge.as_str().into(),
        thumb: Image::default(),
        has_thumb: false,
        has_image: !it.image.is_empty(),
        letter: letter(&it.title).into(),
        index: index as i32,
    }
}

fn row(kind: i32) -> RowData {
    RowData { kind, aspect: DEFAULT_ASPECT, ..Default::default() }
}

fn message_row(text: &str, retry: bool) -> RowData {
    RowData { kind: 5, title: text.into(), retry, aspect: DEFAULT_ASPECT, ..Default::default() }
}

impl App {
    fn ui(&self) -> AppWindow {
        self.ui.upgrade().expect("window alive")
    }

    fn scale(&self) -> f32 {
        self.ui().window().scale_factor()
    }

    // ------------------------------------------------------------ navigation

    fn navigate(self: &Rc<Self>, nav: usize) {
        let Some((label, key, _)) = api::NAV.get(nav) else { return };
        self.stack.borrow_mut().clear();
        self.ctx.config.lock().unwrap().start_nav = nav;
        self.push(Route::Nav(key.to_string()), label, nav as i32);
    }

    fn search(self: &Rc<Self>, query: String) {
        let query = query.trim().to_string();
        if query.is_empty() {
            return;
        }
        self.push(Route::Search(query.clone()), &format!("Search: {query}"), -1);
    }

    fn open(self: &Rc<Self>, section: usize, index: usize) {
        let item = {
            let stack = self.stack.borrow();
            let Some(page) = stack.last().and_then(|v| v.page.as_ref()) else { return };
            page.sections.get(section).and_then(|s| s.items.get(index)).cloned()
        };
        if let Some(it) = item {
            self.push(Route::Item(it.id.clone()), &it.title, -1);
        }
    }

    fn push(self: &Rc<Self>, route: Route, title: &str, nav: i32) {
        {
            let mut stack = self.stack.borrow_mut();
            stack.push(View { route, title: title.to_string(), nav, page: None });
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
            v.page = None;
        }
        self.show_top();
    }

    /// Shows the top of the stack: from the cache, or loads it.
    fn show_top(self: &Rc<Self>) {
        self.epoch.set(self.epoch.get() + 1);
        self.loading_more.set(false);
        let ui = self.ui();
        let (route, cached) = {
            let stack = self.stack.borrow();
            let Some(v) = stack.last() else { return };
            ui.set_page_title(v.title.as_str().into());
            ui.set_nav_selected(v.nav);
            ui.set_can_go_back(stack.len() > 1);
            (v.route.clone(), v.page.is_some())
        };
        ui.invoke_scroll_to_top();
        if cached {
            ui.set_loading(false);
            self.render();
            return;
        }
        ui.set_loading(true);
        self.set_rows(vec![]);
        let (ctx, epoch) = (self.ctx.clone(), self.epoch.get());
        std::thread::spawn(move || {
            let result = ctx.api.page(&route, None);
            with_app(move |app| app.page_loaded(epoch, result));
        });
    }

    fn page_loaded(self: &Rc<Self>, epoch: u64, result: anyhow::Result<Page>) {
        if epoch != self.epoch.get() {
            return;
        }
        self.ui().set_loading(false);
        match result {
            Ok(page) => {
                if let Some(v) = self.stack.borrow_mut().last_mut() {
                    if !page.title.is_empty() {
                        v.title = page.title.clone();
                    }
                    v.page = Some(page);
                }
                if let Some(v) = self.stack.borrow().last() {
                    self.ui().set_page_title(v.title.as_str().into());
                }
                self.render();
            }
            Err(e) => {
                eprintln!("load failed: {e:#}");
                self.set_rows(vec![message_row(&format!("{e:#}"), true)]);
            }
        }
    }

    fn load_more(self: &Rc<Self>) {
        if self.loading_more.get() || self.ui().get_loading() {
            return;
        }
        let (route, token) = {
            let stack = self.stack.borrow();
            let Some(v) = stack.last() else { return };
            let Some(token) = v.page.as_ref().and_then(|p| p.continuation.clone()) else { return };
            (v.route.clone(), token)
        };
        self.loading_more.set(true);
        self.rows.borrow().push(row(6));
        let (ctx, epoch) = (self.ctx.clone(), self.epoch.get());
        std::thread::spawn(move || {
            let result = ctx.api.page(&route, Some(&token));
            with_app(move |app| app.more_loaded(epoch, result));
        });
    }

    /// Appends the next part of the page without rebuilding what is shown,
    /// so the scroll position stays put.
    fn more_loaded(self: &Rc<Self>, epoch: u64, result: anyhow::Result<Page>) {
        if epoch != self.epoch.get() {
            return;
        }
        self.loading_more.set(false);
        let rows = self.rows.borrow().clone();
        if rows.row_count() > 0 && rows.row_data(rows.row_count() - 1).is_some_and(|r| r.kind == 6) {
            rows.remove(rows.row_count() - 1);
        }
        let more = match result {
            Ok(p) => p,
            Err(e) => {
                eprintln!("load more failed: {e:#}");
                self.ui().set_status(format!("Could not load more: {e}").into());
                return;
            }
        };
        enum Add {
            Extend(usize, usize, Vec<model::Item>),
            New(usize, model::Section),
        }
        let adds = {
            let mut stack = self.stack.borrow_mut();
            let Some(page) = stack.last_mut().and_then(|v| v.page.as_mut()) else { return };
            page.continuation = more.continuation;
            let mut adds = Vec::new();
            for (i, sec) in more.sections.into_iter().enumerate() {
                // An untitled first section continues the last one (same list, next part).
                let extend = i == 0
                    && sec.title.is_empty()
                    && page.sections.last().is_some_and(|l| l.layout == sec.layout);
                if extend {
                    let s = page.sections.len() - 1;
                    adds.push(Add::Extend(s, page.sections[s].items.len(), sec.items.clone()));
                    page.sections[s].items.extend(sec.items);
                } else {
                    page.sections.push(sec.clone());
                    adds.push(Add::New(page.sections.len() - 1, sec));
                }
            }
            adds
        };
        for add in adds {
            match add {
                Add::Extend(s, start, items) => self.append_items(s, start, &items),
                Add::New(s, sec) => self.add_section(s, &sec),
            }
        }
    }

    // ------------------------------------------------------------ rendering

    fn set_rows(&self, rows: Vec<RowData>) {
        let model = Rc::new(VecModel::from(rows));
        self.ui().set_rows(ModelRc::from(model.clone()));
        *self.rows.borrow_mut() = model;
        self.section_models.borrow_mut().clear();
    }

    /// Builds the rows for the page on top of the stack.
    fn render(self: &Rc<Self>) {
        self.set_rows(vec![]);
        let page = match self.stack.borrow().last().and_then(|v| v.page.clone()) {
            Some(p) => p,
            None => return,
        };
        if !page.body.is_empty() || !page.image.is_empty() || !page.subtitle.is_empty() {
            let mut hdr = row(4);
            hdr.title = page.title.as_str().into();
            hdr.body = page.body.as_str().into();
            hdr.item.subtitle = page.subtitle.as_str().into();
            hdr.section = -1;
            hdr.item.has_image = !page.image.is_empty();
            self.rows.borrow().push(hdr);
            if !page.image.is_empty() {
                let pos = self.rows.borrow().row_count() - 1;
                self.request_image(page.image.clone(), (HEADER_WIDTH, HEADER_WIDTH * DEFAULT_ASPECT), Target::Row(pos));
            }
        }
        for (s, sec) in page.sections.iter().enumerate() {
            self.add_section(s, sec);
        }
        if page.sections.iter().all(|s| s.items.is_empty()) && page.body.is_empty() {
            self.rows.borrow().push(message_row("Nothing here yet.", false));
        }
    }

    fn add_section(self: &Rc<Self>, s: usize, sec: &model::Section) {
        let rows = self.rows.borrow().clone();
        if !sec.title.is_empty() {
            rows.push(RowData { title: sec.title.as_str().into(), section: s as i32, ..row(0) });
        }
        {
            let mut models = self.section_models.borrow_mut();
            if models.len() <= s {
                models.resize(s + 1, None);
            }
        }
        match sec.layout {
            Layout::Grid | Layout::Shelf => {
                let model = Rc::new(VecModel::<ItemData>::default());
                self.section_models.borrow_mut()[s] = Some(model.clone());
                let kind = if sec.layout == Layout::Grid { 2 } else { 1 };
                rows.push(RowData { items: ModelRc::from(model), section: s as i32, aspect: aspect(sec), ..row(kind) });
                self.append_items(s, 0, &sec.items);
            }
            Layout::List => self.append_items(s, 0, &sec.items),
        }
    }

    /// Adds `items` (which start at `start` in section `s`) to what is shown.
    fn append_items(self: &Rc<Self>, s: usize, start: usize, items: &[model::Item]) {
        let model = self.section_models.borrow().get(s).cloned().flatten();
        let a = {
            let stack = self.stack.borrow();
            stack.last().and_then(|v| v.page.as_ref()).and_then(|p| p.sections.get(s)).map_or(DEFAULT_ASPECT, aspect)
        };
        for (k, it) in items.iter().enumerate() {
            let index = start + k;
            let d = item_data(it, index);
            match &model {
                Some(m) => {
                    m.push(d);
                    self.request_image(it.image.clone(), (CARD_WIDTH, CARD_WIDTH * a), Target::Item(s, index));
                }
                None => {
                    let rows = self.rows.borrow().clone();
                    rows.push(RowData { item: d, section: s as i32, aspect: a, ..row(3) });
                    let size = ((LIST_HEIGHT / a).clamp(LIST_HEIGHT, 160.0), LIST_HEIGHT);
                    self.request_image(it.image.clone(), size, Target::Row(rows.row_count() - 1));
                }
            }
        }
    }

    // ------------------------------------------------------------ images

    fn request_image(self: &Rc<Self>, url: String, size: (f32, f32), target: Target) {
        // `demo:` images are placeholders: the letter tile stays.
        if url.is_empty() || url.starts_with("demo:") {
            return;
        }
        let scale = self.scale();
        let (w, h) = ((size.0 * scale) as u32, (size.1 * scale) as u32);
        if let Some(img) = self.images.borrow().get(&(url.clone(), w, h)).cloned() {
            self.set_image(target, img);
            return;
        }
        let epoch = self.epoch.get();
        self.ctx.thumbs.request(url.clone(), w, h, move |path| {
            with_app(move |app| {
                if epoch != app.epoch.get() {
                    return;
                }
                let Ok(img) = Image::load_from_path(&path) else { return };
                app.images.borrow_mut().insert((url, w, h), img.clone());
                app.set_image(target, img);
            });
        });
    }

    fn set_image(&self, target: Target, img: Image) {
        match target {
            Target::Item(s, i) => {
                let Some(m) = self.section_models.borrow().get(s).cloned().flatten() else { return };
                if let Some(mut d) = m.row_data(i) {
                    d.thumb = img;
                    d.has_thumb = true;
                    m.set_row_data(i, d);
                }
            }
            Target::Row(pos) => {
                let rows = self.rows.borrow().clone();
                if let Some(mut r) = rows.row_data(pos) {
                    r.item.thumb = img;
                    r.item.has_thumb = true;
                    rows.set_row_data(pos, r);
                }
            }
        }
    }

    // ------------------------------------------------------------ misc

    fn current_web_url(&self) -> String {
        let stack = self.stack.borrow();
        stack.last().and_then(|v| v.page.as_ref()).map(|p| p.web_url.clone()).unwrap_or_default()
    }
}

#[derive(Clone, Copy)]
enum Target {
    /// Item `i` of grid/shelf section `s`.
    Item(usize, usize),
    /// A list row or the detail header, by row position.
    Row(usize),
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
    println!("jbzdesktop {}\n\nUsage: jbzdesktop [--demo]\n\n  --demo   sample data, no network or sign-in", env!("CARGO_PKG_VERSION"));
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

    // macOS: draw under a transparent title bar, like most modern Mac apps.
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
    ui.set_nav(ModelRc::new(VecModel::from(
        api::NAV
            .iter()
            .map(|(label, _, icon)| NavData { label: (*label).into(), icon: (*icon).into() })
            .collect::<Vec<_>>(),
    )));
    if let Some((w, h)) = cfg.window {
        ui.window().set_size(slint::LogicalSize::new(w, h));
    }
    if demo {
        ui.set_status("Demo mode: sample data, no network".into());
    }

    let start_nav = cfg.start_nav.min(api::NAV.len() - 1);
    let ctx = Arc::new(Ctx {
        api: api::Client::new(agent.clone(), demo),
        thumbs: thumbs::Loader::new(agent, config::cache_dir().join("images")),
        config: Mutex::new(cfg),
    });
    let app = Rc::new(App {
        ui: ui.as_weak(),
        ctx,
        stack: RefCell::new(Vec::new()),
        epoch: Cell::new(0),
        loading_more: Cell::new(false),
        rows: RefCell::new(Rc::new(VecModel::default())),
        section_models: RefCell::new(Vec::new()),
        images: RefCell::new(HashMap::new()),
    });
    APP.with(|a| *a.borrow_mut() = Some(app.clone()));

    // Wires a UI callback to an App method through a weak reference.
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
    cb!(on_navigate, |a, i| a.navigate(i as usize));
    cb!(on_go_back, |a| a.go_back());
    cb!(on_reload, |a| a.reload());
    cb!(on_search, |a, q| a.search(q.to_string()));
    cb!(on_open, |a, s, i| a.open(s as usize, i as usize));
    cb!(on_load_more, |a| a.load_more());
    cb!(on_open_in_browser, |a| open_url(&a.current_web_url()));
    cb!(on_open_site, |_a| open_url(api::SITE_URL));
    cb!(on_toggle_maximize, |a| {
        use slint::winit_030::WinitWindowAccessor;
        let _ = a.ui().window().with_winit_window(|w| w.set_maximized(!w.is_maximized()));
    });
    cb!(on_drag_window, |a| {
        use slint::winit_030::WinitWindowAccessor;
        let _ = a.ui().window().with_winit_window(|w| w.drag_window());
    });

    app.navigate(start_nav);
    ui.run()?;

    // Save the window size for next time.
    {
        let size = ui.window().size().to_logical(ui.window().scale_factor());
        let mut c = app.ctx.config.lock().unwrap();
        c.window = Some((size.width, size.height));
        c.save();
    }
    APP.with(|a| a.borrow_mut().take());
    Ok(())
}

//! jbzd.com.pl, turned into `model` types. The only file that knows how the
//! site talks (see docs/api-notes.md):
//! - feeds are server-rendered HTML (`<article class="article">` blocks),
//! - the post page is HTML with an ld+json block,
//! - comments and search are the JSON endpoints the site's own JS calls,
//! - sign-in is the site's own `POST /auth/login` plus a session cookie.
//!
//! All calls are blocking; callers run them on background threads.

use crate::model::*;
use anyhow::{Context, Result, bail};
use scraper::{ElementRef, Html, Selector};
use serde_json::Value;
use std::collections::BTreeMap;
use std::sync::Mutex;

pub const SITE_URL: &str = "https://jbzd.com.pl";

/// Działy, as in the site's menu: (name, slug, [(name, slug)]).
pub const CATEGORIES: &[(&str, &str, &[(&str, &str)])] = &[
    ("Humor", "humor", &[("Memy", "humor-memy"), ("Dowcipy", "dowcipy"), ("Pasty", "pasty"), ("Czarny Humor", "czarny-humor"), ("Video", "humor-video"), ("Komiksy", "humor-komiksy"), ("Screeny", "humor-screeny"), ("Templatki", "template")]),
    ("Motoryzacja", "motoryzacja", &[("Memy", "motoryzacja-memy"), ("Dyskusje", "motoryzacja-dyskusje"), ("Ciekawostki", "motoryzacja-ciekawostki")]),
    ("Wiedza", "wiedza", &[("Historia", "wiedza-historia"), ("Astronomia", "wiedza-astronomia"), ("Wojsko", "wiedza-wojsko")]),
    ("Świat", "swiat", &[("Ciekawostki", "swiat-ciekawostki"), ("Wiadomości", "swiat-wiadomosci"), ("Podróże", "swiat-podroze")]),
    ("Sport", "sport", &[("Piłka nożna", "sport-pilka-nozna"), ("Formuła 1", "sport-formula-1"), ("Siatkówka", "sport-siatkowka"), ("Skoki", "sport-skoki")]),
    ("Polityka", "polityka", &[("Humor", "polityka-humor"), ("Informacje", "polityka-informacje"), ("Dyskusje", "polityka-dyskusje")]),
    ("Technologia", "technologa", &[("PC", "technologa-pc"), ("Konsole", "technologa-konsole"), ("Elektronika", "technologa-elektronika"), ("Kryptowaluty", "technologa-kryptowaluty")]),
    ("Inwestycje", "inwestycje", &[]),
    ("Rozrywka", "rozrywka", &[("Gry", "gry"), ("Filmy", "filmy"), ("Muzyka", "music"), ("Metale", "metal"), ("Planszówki", "rozrywka-planszowki")]),
    ("Wojna", "wojna", &[]),
    ("WTF", "wtf", &[]),
    ("Pytanie", "pytanie", &[]),
    ("Kuchnia", "kitchen", &[]),
];

/// The built-in menu, used until a page has been loaded (signed-out list).
pub fn default_categories() -> Vec<Category> {
    CATEGORIES
        .iter()
        .map(|(name, slug, subs)| Category {
            name: name.to_string(),
            slug: slug.to_string(),
            nsfw: false,
            subs: subs.iter().map(|(n, s)| (n.to_string(), s.to_string())).collect(),
        })
        .collect()
}

/// Type filter values (the site's "Filtruj"): (label, `type[]` value).
pub const TYPES: [(&str, &str); 4] = [("Obrazki", "image"), ("Video", "video"), ("Gify", "mp4-gif"), ("Tekst", "article")];

/// Feed options that apply to every feed.
#[derive(Clone, Debug, Default)]
pub struct Filters {
    /// Enabled `type[]` values; empty or all four = no filter.
    pub types: Vec<String>,
    pub hide_politics: bool,
}

/// What sign-in needs next.
#[derive(Debug, PartialEq)]
pub enum SignIn {
    Done(String),
    /// The account has 2FA: ask for the 6-digit code.
    NeedCode,
    /// New device: the site sent an e-mail with a confirmation link.
    ConfirmEmail,
}

pub struct Client {
    agent: ureq::Agent,
    demo: bool,
    /// Cookies for jbzd.com.pl (session, XSRF, remember-me).
    cookies: Mutex<BTreeMap<String, String>>,
}

impl Client {
    pub fn new(agent: ureq::Agent, demo: bool, cookies: BTreeMap<String, String>) -> Self {
        Self { agent, demo, cookies: Mutex::new(cookies) }
    }

    pub fn cookies(&self) -> BTreeMap<String, String> {
        self.cookies.lock().unwrap().clone()
    }

    pub fn clear_cookies(&self) {
        self.cookies.lock().unwrap().clear();
    }

    // ------------------------------------------------------------ feeds

    /// First part of a feed, or the part at `next` (from the previous part).
    pub fn feed(&self, route: &Route, next: Option<&str>, f: &Filters) -> Result<Feed> {
        if self.demo {
            return Ok(crate::demo::feed(route, next, f));
        }
        if let Route::Search(q) = route {
            let page: u32 = next.and_then(|n| n.parse().ok()).unwrap_or(1);
            return self.search(q, page);
        }
        let url = match next {
            Some(n) => with_filters(n, f),
            None => with_filters(&feed_url(route), f),
        };
        let html = self.get_text(&url)?;
        if matches!(route, Route::Random) && html.contains("<title>Logowanie") {
            bail!("Losowe są dostępne po zalogowaniu.");
        }
        let mut feed = parse_feed(&html);
        if f.hide_politics {
            feed.posts.retain(|p| !p.in_category("polityka"));
        }
        Ok(feed)
    }

    fn search(&self, q: &str, page: u32) -> Result<Feed> {
        let enc = urlencode(q);
        let posts = self.get_json(&format!("{SITE_URL}/search/content-media?page={page}&per_page=12&phrase={enc}"))?;
        let mut feed = Feed {
            posts: arr(&posts, "values").iter().filter_map(post_from_json).collect(),
            next: posts["meta"]["has_more_pages"].as_bool().unwrap_or(false).then(|| (page + 1).to_string()),
            ..Default::default()
        };
        if page == 1 {
            if let Ok(tags) = self.get_json(&format!("{SITE_URL}/search/tags?page=1&per_page=12&phrase={enc}")) {
                feed.tags = arr(&tags, "values").iter().filter_map(tag_from_json).collect();
            }
            if let Ok(users) = self.get_json(&format!("{SITE_URL}/search/users?page=1&per_page=8&phrase={enc}")) {
                feed.users = arr(&users, "values").iter().map(user_from_json).filter(|u| !u.name.is_empty()).collect();
            }
        }
        Ok(feed)
    }

    // ------------------------------------------------------------ post pane

    pub fn post(&self, url: &str) -> Result<PostDetail> {
        if self.demo {
            return Ok(crate::demo::post(url));
        }
        parse_post_page(&self.get_text(url)?).context("no post on the page")
    }

    /// `sort` is "best" (najlepsze) or "newest" (najnowsze).
    pub fn comments(&self, post_id: &str, sort: &str, page: u32) -> Result<Comments> {
        if self.demo {
            return Ok(crate::demo::comments(post_id, sort));
        }
        let url = format!("{SITE_URL}/comment/content/listing/{post_id}?page={page}&per_page=50&sort={sort}");
        // The endpoint sometimes answers a bare 404 and works a second later.
        let v = match self.get_json(&url) {
            Ok(v) => v,
            Err(_) => {
                std::thread::sleep(std::time::Duration::from_millis(900));
                self.get_json(&url)?
            }
        };
        Ok(parse_comments(&v))
    }

    // ------------------------------------------------------------ sign-in

    /// Signs in with the site's own form endpoint. The password goes only to
    /// jbzd.com.pl over HTTPS and is not kept.
    pub fn sign_in(&self, login: &str, password: &str) -> Result<SignIn> {
        if self.demo {
            // Demo: shows the signed-in UI and the 2FA step without an account.
            std::thread::sleep(std::time::Duration::from_millis(300));
            return Ok(if password == "2fa" { SignIn::NeedCode } else { SignIn::Done(login.to_string()) });
        }
        self.clear_cookies();
        let home = self.get_text(SITE_URL)?;
        let token = csrf(&home).context("no CSRF token on the page")?;
        let (status, body) =
            self.post_json(&format!("{SITE_URL}/auth/login"), &token, serde_json::json!({"login": login, "password": password}))?;
        if status == 429 {
            bail!("Za dużo prób logowania. Spróbuj za kilka minut.");
        }
        if body["status"] != "success" {
            bail!("{}", error_message(&body));
        }
        // The site's own form takes the user from this response; keep it as a
        // fallback name in case the page doesn't show one.
        let name = body["user"]["name"].as_str().unwrap_or_default().to_string();
        match self.after_sign_in() {
            Err(_) if !name.is_empty() => Ok(SignIn::Done(name)),
            r => r,
        }
    }

    pub fn verify_code(&self, code: &str) -> Result<SignIn> {
        if self.demo {
            return Ok(SignIn::Done("demo".into()));
        }
        let home = self.get_text(SITE_URL)?;
        let token = csrf(&home).context("no CSRF token on the page")?;
        let (_, body) = self.post_json(&format!("{SITE_URL}/auth/tfa/verify"), &token, serde_json::json!({"token": code.trim()}))?;
        if body["status"] != "success" {
            bail!("{}", error_message(&body));
        }
        self.after_sign_in()
    }

    /// Reads the home page to see who we are now, and whether the site still
    /// wants a 2FA code (`#auth-module-tfa`, the form that posts to
    /// `/auth/tfa/verify`) or an e-mail confirmation for a new device.
    /// (`l_vars.tfa.prompt` is only the site's "turn on 2FA" nag, not a login step.)
    fn after_sign_in(&self) -> Result<SignIn> {
        let home = self.get_text(SITE_URL)?;
        if home.contains("id=\"user-verify-login-ip\"") {
            return Ok(SignIn::ConfirmEmail);
        }
        if home.contains("id=\"auth-module-tfa\"") {
            return Ok(SignIn::NeedCode);
        }
        match signed_in_user(&home) {
            Some(name) => Ok(SignIn::Done(name)),
            None => bail!("Logowanie nie powiodło się."),
        }
    }

    /// The signed-in user's name, checked against the site (None = signed out).
    pub fn whoami(&self) -> Result<Option<String>> {
        if self.demo {
            return Ok(None);
        }
        Ok(signed_in_user(&self.get_text(SITE_URL)?))
    }

    pub fn sign_out(&self) {
        if !self.demo {
            // The site's own "wyloguj" link ends the session on the server too.
            let _ = self.get(&format!("{SITE_URL}/wyloguj"), false);
        }
        self.clear_cookies();
    }

    // ------------------------------------------------------------ HTTP

    fn cookie_header(&self) -> String {
        self.cookies.lock().unwrap().iter().map(|(k, v)| format!("{k}={v}")).collect::<Vec<_>>().join("; ")
    }

    fn take_cookies(&self, resp: &ureq::http::Response<ureq::Body>) {
        let mut jar = self.cookies.lock().unwrap();
        for h in resp.headers().get_all("set-cookie") {
            let Ok(h) = h.to_str() else { continue };
            let first = h.split(';').next().unwrap_or("");
            if let Some((k, v)) = first.split_once('=') {
                let expired = h.to_ascii_lowercase().contains("max-age=0") || v == "deleted" || v.is_empty();
                if expired {
                    jar.remove(k.trim());
                } else {
                    jar.insert(k.trim().to_string(), v.trim().to_string());
                }
            }
        }
    }

    fn get(&self, url: &str, json: bool) -> Result<(u16, String)> {
        let mut req = self.agent.get(url).header("Accept-Language", "pl,en;q=0.5");
        if json {
            req = req.header("Accept", "application/json").header("X-Requested-With", "XMLHttpRequest");
        }
        let cookies = self.cookie_header();
        if !cookies.is_empty() && url.starts_with(SITE_URL) {
            req = req.header("Cookie", &cookies);
        }
        let mut resp = req.config().http_status_as_error(false).build().call()?;
        self.take_cookies(&resp);
        let status = resp.status().as_u16();
        let text = resp.body_mut().with_config().limit(16 << 20).read_to_string()?;
        Ok((status, text))
    }

    fn get_text(&self, url: &str) -> Result<String> {
        let (status, text) = self.get(url, false)?;
        if !(200..300).contains(&status) {
            bail!("{status} z {url}");
        }
        Ok(text)
    }

    fn get_json(&self, url: &str) -> Result<Value> {
        let (status, text) = self.get(url, true)?;
        if !(200..300).contains(&status) {
            bail!("{status} z {url}: {}", text.chars().take(200).collect::<String>());
        }
        Ok(serde_json::from_str(&text)?)
    }

    fn post_json(&self, url: &str, csrf: &str, body: Value) -> Result<(u16, Value)> {
        let mut resp = self
            .agent
            .post(url)
            .header("Accept", "application/json")
            .header("X-Requested-With", "XMLHttpRequest")
            .header("X-CSRF-TOKEN", csrf)
            .header("Cookie", &self.cookie_header())
            .header("Origin", SITE_URL)
            .header("Referer", &format!("{SITE_URL}/"))
            .config()
            .http_status_as_error(false)
            .build()
            .send_json(body)?;
        self.take_cookies(&resp);
        let status = resp.status().as_u16();
        let text = resp.body_mut().read_to_string().unwrap_or_default();
        Ok((status, serde_json::from_str(&text).unwrap_or(Value::Null)))
    }
}

// ------------------------------------------------------------ URLs

pub fn feed_url(route: &Route) -> String {
    match route {
        Route::Main => format!("{SITE_URL}/"),
        Route::Queue => format!("{SITE_URL}/oczekujace"),
        Route::Top(p) => format!("{SITE_URL}/?date-preset={p}"),
        Route::Random => format!("{SITE_URL}/losowe"),
        Route::Category { slug, .. } => format!("{SITE_URL}/{slug}"),
        Route::Tag { id, slug, .. } => format!("{SITE_URL}/tag/{id}/{slug}"),
        Route::User { slug, .. } => format!("{SITE_URL}/uzytkownik/{slug}"),
        Route::Search(q) => format!("{SITE_URL}/wyszukaj/obrazki?phrase={}", urlencode(q)),
    }
}

/// Adds the type filter to a feed URL (keeping what is already there).
fn with_filters(url: &str, f: &Filters) -> String {
    if f.types.is_empty() || f.types.len() >= TYPES.len() || url.contains("type%5B") || url.contains("type[") {
        return url.to_string();
    }
    let q: Vec<String> = f.types.iter().map(|t| format!("type%5B%5D={t}")).collect();
    format!("{url}{}{}", if url.contains('?') { "&" } else { "?" }, q.join("&"))
}

pub fn urlencode(s: &str) -> String {
    s.bytes()
        .map(|b| match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => (b as char).to_string(),
            _ => format!("%{b:02X}"),
        })
        .collect()
}

pub fn category_name(slug: &str) -> Option<String> {
    for (name, s, subs) in CATEGORIES {
        if *s == slug {
            return Some(name.to_string());
        }
        for (sub, ss) in subs.iter() {
            if *ss == slug {
                return Some(format!("{name} › {sub}"));
            }
        }
    }
    None
}

// ------------------------------------------------------------ HTML parsing

fn sel(s: &str) -> Selector {
    Selector::parse(s).expect("valid selector")
}

fn text_of(e: ElementRef) -> String {
    let t: String = e.text().collect::<Vec<_>>().join(" ");
    t.split_whitespace().collect::<Vec<_>>().join(" ")
}

fn slug_of(href: &str) -> String {
    href.trim_end_matches('/').rsplit('/').next().unwrap_or("").to_string()
}

/// Parses a feed page: every `<article class="article">` and the next-page link.
pub fn parse_feed(html: &str) -> Feed {
    let doc = Html::parse_document(html);
    let posts = doc.select(&sel("article.article[data-content-id]")).filter_map(parse_article).collect();
    let next = doc
        .select(&sel("a.pagination-next"))
        .next()
        .and_then(|a| a.value().attr("href"))
        .filter(|h| h.starts_with("http"))
        .map(|h| h.replace("&amp;", "&"));
    Feed { posts, next, categories: parse_categories(&doc), ..Default::default() }
}

/// The Działy menu: `.nav-categories-side-element` blocks, each a parent link
/// (with a `span.nsfw` "+18" badge on some) and a `ul` of poddziały.
fn parse_categories(doc: &Html) -> Vec<Category> {
    let mut out: Vec<Category> = Vec::new();
    for el in doc.select(&sel(".nav-categories-side-element")) {
        let Some(head) = el.select(&sel(":scope > .content")).next() else { continue };
        let Some(a) = head.select(&sel("a")).next() else { continue };
        let slug = slug_of(a.value().attr("href").unwrap_or(""));
        if slug.is_empty() || out.iter().any(|c| c.slug == slug) {
            continue;
        }
        let subs = el
            .select(&sel(":scope > ul > li > .content > a"))
            .map(|s| (text_of(s), slug_of(s.value().attr("href").unwrap_or(""))))
            .filter(|(n, s)| !n.is_empty() && !s.is_empty())
            .collect();
        out.push(Category { name: text_of(a), slug, nsfw: head.select(&sel(".nsfw")).next().is_some(), subs });
    }
    out
}

fn parse_article(a: ElementRef) -> Option<Post> {
    let id = a.value().attr("data-content-id")?.to_string();
    let link = a.select(&sel(".article-title h2 a, .article-title h1 a, .article-title-text a")).next()?;
    let mut post = Post {
        id,
        title: text_of(link),
        url: link.value().attr("href").unwrap_or_default().to_string(),
        ..Default::default()
    };
    if let Some(c) = a.select(&sel("a.article-category-parent")).next() {
        post.category = Some((text_of(c), slug_of(c.value().attr("href").unwrap_or(""))));
    }
    if let Some(c) = a.select(&sel("a.article-category")).next() {
        let pair = (text_of(c), slug_of(c.value().attr("href").unwrap_or("")));
        if post.category.is_none() {
            post.category = Some(pair);
        } else {
            post.subcategory = Some(pair);
        }
    }
    post.time_ago = a.select(&sel(".article-time")).next().map(text_of).unwrap_or_default();
    post.comments = a
        .select(&sel(".article-title-comments-count span"))
        .next()
        .and_then(|e| text_of(e).parse().ok())
        .unwrap_or(0);
    if let Some(v) = a.select(&sel("vote")).next() {
        post.score = v.value().attr(":score").and_then(|s| s.parse().ok()).unwrap_or(0);
    }
    if let Some(b) = a.select(&sel("content-badges-view")).next()
        && let Some(json) = b.value().attr(":model-badge")
        && let Ok(v) = serde_json::from_str::<Value>(json)
    {
        post.coins = coins(&v);
    }
    post.tags = a
        .select(&sel("a[href*=\"/tag/\"]"))
        .filter_map(|t| {
            let href = t.value().attr("href")?;
            let parts: Vec<&str> = href.split("/tag/").nth(1)?.split('/').collect();
            Some(Tag {
                id: parts.first()?.to_string(),
                slug: parts.get(1).unwrap_or(&"").to_string(),
                name: text_of(t).trim_start_matches('#').to_string(),
            })
        })
        .collect();
    // Media sit in `.article-container`, or (videos) in a bare `.article-image`;
    // the whole `.article-content` covers both.
    post.media = parse_media(a.select(&sel(".article-content")).next().unwrap_or(a));
    Some(post)
}

fn coins(v: &Value) -> Coins {
    let n = |k: &str| v[k].as_u64().unwrap_or(0) as u32;
    Coins { wyp: n("wyp"), gold: n("gold"), silver: n("silver"), stone: n("stone") }
}

/// The post's media elements in page order: images, videos, text blocks.
fn parse_media(container: ElementRef) -> Vec<Media> {
    let mut out = Vec::new();
    for node in container.descendants() {
        let Some(e) = ElementRef::wrap(node) else { continue };
        let v = e.value();
        match v.name() {
            "img" if v.has_class("article-image", scraper::CaseSensitivity::AsciiCaseInsensitive) => {
                let url = v.attr("src").unwrap_or_default().to_string();
                if url.is_empty() {
                    continue;
                }
                let width = v.attr("width").and_then(|w| w.parse().ok()).unwrap_or(600);
                let height = v.attr("height").and_then(|w| w.parse().ok()).unwrap_or(0);
                out.push(Media::Image { url, width, height });
            }
            "videoplyr" => {
                let url = v.attr("video_url").unwrap_or_default().to_string();
                let opts: Value = v.attr(":options").and_then(|o| serde_json::from_str(o).ok()).unwrap_or(Value::Null);
                let gif = opts["loop"]["active"] == true && opts["muted"] == true;
                out.push(Media::Video {
                    url,
                    poster: opts["poster"].as_str().unwrap_or_default().to_string(),
                    width: opts["width"].as_u64().unwrap_or(0) as u32,
                    height: opts["height"].as_u64().unwrap_or(0) as u32,
                    gif,
                });
            }
            "iframe" => {
                let src = v.attr("src").unwrap_or_default();
                if let Some(id) = youtube_id(src) {
                    out.push(Media::Embed {
                        url: format!("https://www.youtube.com/watch?v={id}"),
                        poster: format!("https://img.youtube.com/vi/{id}/hqdefault.jpg"),
                        width: 16,
                        height: 9,
                    });
                }
            }
            "div" if v.has_class("article-description", scraper::CaseSensitivity::AsciiCaseInsensitive) => {
                let text = text_of(e);
                if !text.is_empty() {
                    let classes: Vec<&str> = v.classes().collect();
                    let inner = e.html();
                    out.push(Media::Text {
                        text,
                        red: classes.contains(&"red") || inner.contains("#de2127"),
                        large: classes.contains(&"large"),
                    });
                }
            }
            _ => {}
        }
    }
    out
}

fn youtube_id(src: &str) -> Option<String> {
    let rest = src.split("youtube.com/embed/").nth(1).or_else(|| src.split("youtu.be/").nth(1))?;
    let id: String = rest.chars().take_while(|c| c.is_ascii_alphanumeric() || *c == '-' || *c == '_').collect();
    (!id.is_empty()).then_some(id)
}

/// The post page: the article (with tags) plus author and date from ld+json.
pub fn parse_post_page(html: &str) -> Option<PostDetail> {
    let doc = Html::parse_document(html);
    let mut post = doc.select(&sel("article.article[data-content-id]")).find_map(parse_article)?;
    let mut date = String::new();
    for s in doc.select(&sel("script[type=\"application/ld+json\"]")) {
        let Ok(v) = serde_json::from_str::<Value>(&s.text().collect::<String>()) else { continue };
        let Some(graph) = v["@graph"].as_array() else { continue };
        for node in graph {
            if node["@type"] == "DiscussionForumPosting" {
                let url = node["author"]["url"].as_str().unwrap_or_default();
                post.author = Some(User {
                    name: node["author"]["name"].as_str().unwrap_or_default().to_string(),
                    slug: slug_of(url),
                    ..Default::default()
                });
                date = pretty_date(node["datePublished"].as_str().unwrap_or_default());
            }
        }
    }
    Some(PostDetail { post, date })
}

/// The page's CSRF token (`<meta name="csrf-token">`).
fn csrf(html: &str) -> Option<String> {
    let doc = Html::parse_document(html);
    doc.select(&sel("meta[name=\"csrf-token\"]")).next()?.value().attr("content").map(str::to_string)
}

/// One `l_vars.<name> = <json>;` assignment from the page's inline script.
fn l_var(html: &str, name: &str) -> Option<Value> {
    let key = format!("l_vars.{name} = ");
    let start = html.find(&key)? + key.len();
    let mut de = serde_json::Deserializer::from_str(&html[start..]).into_iter::<Value>();
    de.next()?.ok()
}

fn signed_in_user(html: &str) -> Option<String> {
    let u = l_var(html, "user")?;
    let name = u["name"].as_str().or_else(|| u["user"]["name"].as_str())?;
    Some(name.to_string())
}

fn error_message(body: &Value) -> String {
    if let Some(errs) = body["errors"].as_object()
        && let Some(first) = errs.values().filter_map(|v| v[0].as_str()).next()
    {
        return first.to_string();
    }
    body["message"].as_str().filter(|m| !m.is_empty()).unwrap_or("Nieprawidłowy login lub hasło.").to_string()
}

// ------------------------------------------------------------ JSON parsing

fn arr<'a>(v: &'a Value, key: &str) -> &'a [Value] {
    v[key].as_array().map(|a| a.as_slice()).unwrap_or(&[])
}

fn sv(v: &Value) -> String {
    match v {
        Value::String(s) => s.clone(),
        Value::Number(n) => n.to_string(),
        _ => String::new(),
    }
}

fn user_from_json(u: &Value) -> User {
    let avatar = u["avatar_url"]["small"].as_str().or_else(|| u["avatar_url"]["original"].as_str()).unwrap_or_default();
    User {
        name: sv(&u["name"]),
        slug: u["slug"].as_str().map(str::to_string).unwrap_or_else(|| slug_of(u["url"].as_str().unwrap_or(""))),
        avatar: if avatar.ends_with("/default.jpg") { String::new() } else { avatar.to_string() },
        color: u["color"].as_str().unwrap_or_default().to_string(),
    }
}

fn tag_from_json(t: &Value) -> Option<Tag> {
    Some(Tag { id: sv(&t["id"]), slug: t["slug"].as_str()?.to_string(), name: t["name"].as_str()?.to_string() })
}

/// A post from the search API (full content objects with media).
fn post_from_json(v: &Value) -> Option<Post> {
    let (cat, sub) = match v["state"].as_str() {
        Some(slug) => {
            let parent = CATEGORIES.iter().find(|(_, s, subs)| *s == slug || subs.iter().any(|(_, ss)| *ss == slug));
            match parent {
                Some((pname, ps, subs)) if *ps != slug => {
                    let sname = subs.iter().find(|(_, ss)| *ss == slug).map(|(n, _)| *n).unwrap_or(slug);
                    (Some((pname.to_string(), ps.to_string())), Some((sname.to_string(), slug.to_string())))
                }
                Some((pname, ps, _)) => (Some((pname.to_string(), ps.to_string())), None),
                None => (Some((slug.to_string(), slug.to_string())), None),
            }
        }
        None => (None, None),
    };
    let mut media = Vec::new();
    for m in arr(v, "media") {
        let p = &m["params"];
        let urls = &m["media"];
        let n = |k: &str| p[k].as_u64().unwrap_or(0) as u32;
        match m["type"].as_str().unwrap_or("") {
            "image" => media.push(Media::Image { url: sv(&urls["normal"]), width: n("width"), height: n("height") }),
            "mp4" | "mp4-gif" => media.push(Media::Video {
                url: sv(&urls["video"]),
                poster: sv(&urls["normal"]),
                width: if n("image_width") > 0 { n("image_width") } else { n("width") },
                height: if n("image_height") > 0 { n("image_height") } else { n("height") },
                gif: m["type"] == "mp4-gif",
            }),
            "video" => media.push(Media::Embed {
                url: sv(&p["url"]),
                poster: sv(&urls["normal"]),
                width: n("image_width").max(16),
                height: n("image_height").max(9),
            }),
            "article" => {
                let raw = sv(&p["description"]);
                let text = strip_bbcode(&raw);
                if !text.is_empty() {
                    media.push(Media::Text { red: raw.contains("#de2127"), large: raw.contains("[size="), text });
                }
            }
            _ => {}
        }
    }
    let author = v["user"].is_object().then(|| user_from_json(&v["user"]));
    Some(Post {
        id: sv(&v["id"]),
        title: v["title"].as_str()?.to_string(),
        url: v["url"].as_str()?.to_string(),
        category: cat,
        subcategory: sub,
        time_ago: pretty_date(v["published_at"].as_str().unwrap_or_default()),
        comments: v["comments_count"].as_u64().unwrap_or(0) as u32,
        score: v["plus"].as_i64().unwrap_or(0),
        coins: Coins::default(),
        media,
        author,
        tags: arr(v, "tags").iter().filter_map(tag_from_json).collect(),
    })
}

fn comment_from_json(c: &Value) -> Comment {
    let media = arr(c, "media")
        .iter()
        .map(|m| {
            let p = &m["params"];
            CommentMedia {
                image: sv(&m["media"]["image"]),
                video: sv(&m["media"]["video"]),
                width: p["image_width"].as_u64().or(p["width"].as_u64()).unwrap_or(0) as u32,
                height: p["image_height"].as_u64().or(p["height"].as_u64()).unwrap_or(0) as u32,
            }
        })
        .filter(|m| !m.image.is_empty() || !m.video.is_empty())
        .collect();
    let text = sv(&c["comment"]);
    let hidden = c["offensive"] == true && text.trim_matches('-').is_empty();
    Comment {
        id: sv(&c["id"]),
        user: user_from_json(&c["user"]),
        time_ago: sv(&c["date_since"]),
        text: if hidden { String::new() } else { decode_entities(&strip_tags(&text)) },
        score: c["score"].as_i64().unwrap_or(0),
        hidden,
        removed: c["removed"] == true,
        media: if hidden { Vec::new() } else { media },
        replies: arr(c, "children").iter().map(comment_from_json).collect(),
    }
}

pub fn parse_comments(v: &Value) -> Comments {
    let p = &v["pagination"];
    let current = p["current_page"].as_u64().unwrap_or(1) as u32;
    let last = p["last_page"].as_u64().unwrap_or(1) as u32;
    Comments {
        total: v["total_count"].as_u64().or(p["total"].as_u64()).unwrap_or(0) as u32,
        items: arr(p, "data").iter().map(comment_from_json).collect(),
        next_page: (current < last).then_some(current + 1),
    }
}

// ------------------------------------------------------------ text helpers

fn strip_tags(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut in_tag = false;
    for ch in s.chars() {
        match ch {
            '<' => in_tag = true,
            '>' if in_tag => in_tag = false,
            _ if !in_tag => out.push(ch),
            _ => {}
        }
    }
    out
}

fn strip_bbcode(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut in_tag = false;
    for ch in s.chars() {
        match ch {
            '[' => in_tag = true,
            ']' if in_tag => in_tag = false,
            _ if !in_tag => out.push(ch),
            _ => {}
        }
    }
    decode_entities(out.trim())
}

pub fn decode_entities(s: &str) -> String {
    s.replace("&quot;", "\"").replace("&#039;", "'").replace("&lt;", "<").replace("&gt;", ">").replace("&amp;", "&")
}

const MONTHS: [&str; 12] = ["sty", "lut", "mar", "kwi", "maj", "cze", "lip", "sie", "wrz", "paź", "lis", "gru"];

/// "2026-12-13 20:16:58" or "2026-12-13T20:16:58+01:00" → "13 gru 2026, 20:16".
pub fn pretty_date(s: &str) -> String {
    let d: Vec<u32> = s.split(|c: char| !c.is_ascii_digit()).filter(|p| !p.is_empty()).filter_map(|p| p.parse().ok()).collect();
    if d.len() < 5 || !(1..=12).contains(&d[1]) {
        return s.to_string();
    }
    format!("{} {} {}, {}:{:02}", d[2], MONTHS[d[1] as usize - 1], d[0], d[3], d[4])
}

#[cfg(test)]
mod tests {
    use super::*;

    // Synthetic markup with the same structure as the site's (see docs/api-notes.md).
    const FEED: &str = r##"<html><head><meta name="csrf-token" content="tok123"></head><body>
    <article class="article" data-content-id="101">
      <div class="article-content">
        <div class="article-title"><div class="article-title-text"><div><h2><a href="https://jbzd.com.pl/obr/101/kot-w-pudle">
            Kot w pudle &amp; reszta</a></h2></div></div>
          <div class="article-badges-container"><content-badges-view :id="101" type="content"
             :model-badge='{"badgeable_id":101,"gold":9,"silver":2,"stone":3,"wyp":1}'></content-badges-view></div></div>
        <div class="article-details"><div class="article-info">
          <a href="https://jbzd.com.pl/humor" class="article-category-parent">Humor</a>
          <a href="https://jbzd.com.pl/humor-memy" class="article-category">Memy</a>
          <span class="article-time" data-date="2026-12-13 06:56:07"> 14 godz. </span></div>
          <div class="article-title-comments-count"><span>33</span></div></div>
        <div class="article-container"><div class="article-elements">
          <a href="#"><div class="article-description large red image"><b>Kiedy szef:</b></div></a>
          <div class="article-image article-media-image"><a href="#"><img width="600" height="400" src="https://i1.jbzd.com.pl/a.jpg" class="article-image" alt=""/></a></div>
          <div class="video-player"><videoplyr id='video-101' video_url='https://i1.jbzd.com.pl/v.mp4' :options='{"poster":null,"muted":true,"autoplay":true,"loop":{"active":true}}' /></div>
        </div></div>
      </div>
      <div class="article-actions"><div class="article-action"><vote :default_active="false" :id="101" :score="580"></vote></div></div>
    </article>
    <article class="article" data-content-id="102">
      <div class="article-title"><h2><a href="https://jbzd.com.pl/obr/102/x">Wideo</a></h2></div>
      <div class="article-details"><a href="https://jbzd.com.pl/polityka-humor" class="article-category">Humor</a></div>
      <div class="article-container"><videoplyr id='video-102' video_url='https://i1.jbzd.com.pl/w.mp4' :options='{"width":720,"height":1280,"poster":"https:\/\/i1.jbzd.com.pl\/p.jpg","muted":false,"loop":{"active":false}}' /></div>
    </article>
    <article class="article" data-content-id="103">
      <div class="article-content">
        <div class="article-title"><h2><a href="https://jbzd.com.pl/obr/103/y">Bez kontenera</a></h2></div>
        <div class="article-image"><div class="video-player"><img class="video-player-badge" src="https://jbzd.com.pl/images/video-age-18.png" />
          <videoplyr id='video-103' video_url='https://i1.jbzd.com.pl/z.mp4' :options='{"width":1988,"height":1080,"poster":"https:\/\/i1.jbzd.com.pl\/q.jpg","muted":false,"loop":{"active":false}}' /></div></div>
      </div>
    </article>
    <div class="pagination"><a href="https://jbzd.com.pl/str/2" class="pagination-next">następna strona</a></div>
    <div class="nav-categories"><div class="nav-categories-side">
      <div class="nav-categories-side-element"><div class="content"><a href="https://jbzd.com.pl/humor">Humor</a></div>
        <ul><li><div class="content"><a href="https://jbzd.com.pl/humor-memy">Memy</a></div></li></ul></div>
      <div class="nav-categories-side-element"><div class="content"><a href="https://jbzd.com.pl/anime">Anime</a><span class="nsfw">+18</span></div>
        <ul><li><div class="content"><a href="https://jbzd.com.pl/anime-sfw">SFW</a></div></li><li><div class="content"><a href="https://jbzd.com.pl/anime-nsfw">NSFW</a></div></li></ul></div>
      <div class="nav-categories-side-element"><div class="content"><a href="https://jbzd.com.pl/wtf">WTF</a></div></div>
    </div></div>
    <script>window.l_vars = window.l_vars || {};l_vars.tfa = {"enabled":true,"required":false,"prompt":false};l_vars.user = null;</script>
    </body></html>"##;

    #[test]
    fn parses_feed() {
        let f = parse_feed(FEED);
        assert_eq!(f.next.as_deref(), Some("https://jbzd.com.pl/str/2"));
        assert_eq!(f.categories.len(), 3);
        assert_eq!(f.categories[1], Category {
            name: "Anime".into(),
            slug: "anime".into(),
            nsfw: true,
            subs: vec![("SFW".into(), "anime-sfw".into()), ("NSFW".into(), "anime-nsfw".into())],
        });
        assert!(f.categories[2].subs.is_empty() && !f.categories[0].nsfw);
        assert_eq!(f.posts.len(), 3);
        // Video posts without `.article-container` (bare `.article-image`), with the 18+ badge img.
        assert_eq!(f.posts[2].media.len(), 1);
        assert!(matches!(&f.posts[2].media[0], Media::Video { width: 1988, gif: false, .. }));
        let p = &f.posts[0];
        assert_eq!(p.id, "101");
        assert_eq!(p.title, "Kot w pudle & reszta");
        assert_eq!(p.category, Some(("Humor".into(), "humor".into())));
        assert_eq!(p.subcategory, Some(("Memy".into(), "humor-memy".into())));
        assert_eq!((p.time_ago.as_str(), p.comments, p.score), ("14 godz.", 33, 580));
        assert_eq!(p.coins, Coins { wyp: 1, gold: 9, silver: 2, stone: 3 });
        assert_eq!(p.media.len(), 3);
        assert_eq!(p.media[0], Media::Text { text: "Kiedy szef:".into(), red: true, large: true });
        assert_eq!(p.media[1], Media::Image { url: "https://i1.jbzd.com.pl/a.jpg".into(), width: 600, height: 400 });
        assert!(matches!(&p.media[2], Media::Video { gif: true, poster, .. } if poster.is_empty()));
        let v = &f.posts[1];
        assert!(matches!(&v.media[0], Media::Video { gif: false, width: 720, height: 1280, poster, .. } if poster == "https://i1.jbzd.com.pl/p.jpg"));
        assert!(v.in_category("polityka"));
        assert!(!p.in_category("polityka"));
    }

    #[test]
    fn page_state() {
        assert_eq!(csrf(FEED).as_deref(), Some("tok123"));
        assert_eq!(signed_in_user(FEED), None);
        assert_eq!(l_var(FEED, "tfa").unwrap()["prompt"], false);
        let signed = FEED.replace("l_vars.user = null", r#"l_vars.user = {"id":5,"name":"kot_filemon"}"#);
        assert_eq!(signed_in_user(&signed).as_deref(), Some("kot_filemon"));
    }

    #[test]
    fn filters_and_links() {
        let f = Filters { types: vec!["video".into(), "mp4-gif".into()], hide_politics: false };
        assert_eq!(with_filters("https://jbzd.com.pl/", &f), "https://jbzd.com.pl/?type%5B%5D=video&type%5B%5D=mp4-gif");
        assert_eq!(
            with_filters("https://jbzd.com.pl/?date-preset=24h", &f),
            "https://jbzd.com.pl/?date-preset=24h&type%5B%5D=video&type%5B%5D=mp4-gif"
        );
        assert_eq!(with_filters("https://jbzd.com.pl/", &Filters::default()), "https://jbzd.com.pl/");
        assert_eq!(category_name("humor-memy").as_deref(), Some("Humor › Memy"));
        assert_eq!(urlencode("kot ż"), "kot%20%C5%BC");
    }

    #[test]
    fn parses_comments_and_search() {
        let v: Value = serde_json::json!({"status":"success","total_count":3,"pagination":{"current_page":1,"last_page":2,"data":[
            {"id":1,"comment":"Elfy &amp; ludzie","score":4,"offensive":false,"removed":false,"date_since":"12 min.",
             "user":{"name":"kacu","slug":"kacu","color":"#8BD82B","avatar_url":{"small":"https://i1.jbzd.com.pl/users/small/a.jpg"}},
             "media":[],"children":[{"id":2,"comment":"----","score":1,"offensive":true,"date_since":"5 min.","user":{"name":"x","color":"#f00"},"media":[{"type":"mp4-gif","params":{"width":553,"height":393},"media":{"video":"https://i1.jbzd.com.pl/c.mp4"}}],"children":[]}]}]}});
        let c = parse_comments(&v);
        assert_eq!((c.total, c.next_page, c.items.len()), (3, Some(2), 1));
        assert_eq!(c.items[0].text, "Elfy & ludzie");
        assert_eq!(c.items[0].user.color, "#8BD82B");
        assert!(c.items[0].replies[0].hidden);
        assert!(c.items[0].replies[0].media.is_empty());

        let s: Value = serde_json::json!({"id":7,"title":"Kot","url":"https://jbzd.com.pl/obr/7/kot","state":"humor-memy","plus":56,"comments_count":2,
            "published_at":"2023-08-31 11:42:55","user":{"name":"Sugo","slug":"sugo","color":"#f0cc00","avatar_url":{"small":"https://i1.jbzd.com.pl/users/default.jpg"}},
            "tags":[{"id":369,"name":"kot","slug":"kot"}],
            "media":[{"type":"article","params":{"description":"[color=#de2127][size=3][b]Czym się bawi kot?[/b][/size][/color]"}},
                     {"type":"mp4","params":{"image_width":600,"image_height":338},"media":{"video":"https://i1.jbzd.com.pl/v.mp4","normal":"https://i1.jbzd.com.pl/p.jpg"}}]});
        let p = post_from_json(&s).unwrap();
        assert_eq!(p.subcategory, Some(("Memy".into(), "humor-memy".into())));
        assert_eq!(p.time_ago, "31 sie 2023, 11:42");
        assert_eq!(p.media[0], Media::Text { text: "Czym się bawi kot?".into(), red: true, large: true });
        assert!(matches!(&p.media[1], Media::Video { width: 600, height: 338, gif: false, .. }));
        assert_eq!(p.author.unwrap().avatar, "");
    }

    /// Parses real pages saved from the site: `JBZD_PAGES=a.html:b.html cargo test real_pages -- --ignored --nocapture`.
    #[test]
    #[ignore]
    fn real_pages() {
        let paths = std::env::var("JBZD_PAGES").unwrap_or_default();
        for path in paths.split(':').filter(|p| !p.is_empty()) {
            let html = std::fs::read_to_string(path).unwrap();
            let f = parse_feed(&html);
            println!("{path}: {} posts, next {:?}, {} działy ({} +18)", f.posts.len(), f.next, f.categories.len(), f.categories.iter().filter(|c| c.nsfw).count());
            for p in &f.posts {
                let kinds: Vec<&str> = p.media.iter().map(|m| match m {
                    Media::Image { .. } => "img",
                    Media::Video { gif: true, .. } => "gif",
                    Media::Video { .. } => "video",
                    Media::Embed { .. } => "embed",
                    Media::Text { .. } => "text",
                }).collect();
                println!("  {} {:?} {:?} {} {} {:?}", p.id, p.title, p.category, p.score, p.comments, kinds);
                assert!(!p.title.is_empty() && !p.media.is_empty(), "post {} parsed empty", p.id);
            }
            if let Some(d) = parse_post_page(&html) {
                println!("  post page: author {:?}, date {}, tags {}", d.post.author.map(|a| a.name), d.date, d.post.tags.len());
            }
        }
    }
}

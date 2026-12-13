//! The app's own data model. `api.rs` turns the site's HTML and JSON into
//! these; the UI only ever sees them (through `main.rs`).
//!
//! jbzd is a feed of posts, so the template's generic sections/items model
//! was replaced by posts made of media elements, plus a comment thread for
//! the post pane.

/// Where a feed comes from. Every navigation is a `Route`, so back, reload
/// and "open in browser" work the same way for all of them.
#[derive(Clone, Debug, PartialEq)]
pub enum Route {
    /// Główna (`/`).
    Main,
    /// Oczekujące (`/oczekujace`).
    Queue,
    /// Top: the main feed with a date preset (6h, 12h, 24h, 48h, 7d).
    Top(String),
    /// Losowe (`/losowe`), signed in only.
    Random,
    /// A dział by its slug (`humor`, `humor-memy`), with its display name.
    Category { slug: String, name: String },
    /// A tag feed: `/tag/<id>/<slug>`.
    Tag { id: String, slug: String, name: String },
    /// A user's posts: `/uzytkownik/<slug>`.
    User { slug: String, name: String },
    Search(String),
}

impl Route {
    pub fn title(&self) -> String {
        match self {
            Route::Main => "Strona główna".into(),
            Route::Queue => "Oczekujące".into(),
            Route::Top(p) => format!("Top · {}", preset_label(p)),
            Route::Random => "Losowe".into(),
            Route::Category { name, .. } => name.clone(),
            Route::Tag { name, .. } => format!("#{name}"),
            Route::User { name, .. } => name.clone(),
            Route::Search(q) => format!("Szukaj: „{q}”"),
        }
    }
}

pub fn preset_label(p: &str) -> &'static str {
    match p {
        "6h" => "ostatnie 6 godzin",
        "12h" => "ostatnie 12 godzin",
        "48h" => "ostatnie 48 godzin",
        "7d" => "ostatnie 7 dni",
        _ => "ostatnie 24 godziny",
    }
}

/// A dział from the site's menu, with its poddziały. Signed-in users see more
/// of them (the +18 ones), so the app reads the menu from each page it loads.
#[derive(Clone, Debug, Default, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct Category {
    pub name: String,
    pub slug: String,
    /// Marked "+18" on the site.
    pub nsfw: bool,
    pub subs: Vec<(String, String)>,
}

/// One loaded part of a feed: posts plus where the next part is.
#[derive(Clone, Debug, Default)]
pub struct Feed {
    pub posts: Vec<Post>,
    /// Absolute URL (HTML feeds) or page number (search) of the next part.
    pub next: Option<String>,
    /// Search only: matching tags and users, shown above the posts.
    pub tags: Vec<Tag>,
    pub users: Vec<User>,
    /// The Działy menu of the page (HTML feeds only; empty otherwise).
    pub categories: Vec<Category>,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Coins {
    pub wyp: u32,
    pub gold: u32,
    pub silver: u32,
    pub stone: u32,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Tag {
    pub id: String,
    pub slug: String,
    pub name: String,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct User {
    pub name: String,
    pub slug: String,
    pub avatar: String,
    /// The nick colour the site gives each user ("#8BD82B"), or "".
    pub color: String,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Post {
    pub id: String,
    pub title: String,
    pub url: String,
    /// (name, slug) of the dział and the poddział, if any.
    pub category: Option<(String, String)>,
    pub subcategory: Option<(String, String)>,
    /// As the site writes it: "14 godz.", "1 d".
    pub time_ago: String,
    pub comments: u32,
    pub score: i64,
    pub coins: Coins,
    pub media: Vec<Media>,
    /// Known on the post page and in search results, not in HTML feeds.
    pub author: Option<User>,
    pub tags: Vec<Tag>,
}

impl Post {
    /// The dział slugs this post is in, for the local "hide Polityka" filter.
    pub fn in_category(&self, prefix: &str) -> bool {
        [&self.category, &self.subcategory]
            .iter()
            .any(|c| c.as_ref().is_some_and(|(_, slug)| slug == prefix || slug.starts_with(&format!("{prefix}-"))))
    }
}

#[derive(Clone, Debug, PartialEq)]
pub enum Media {
    Image { url: String, width: u32, height: u32 },
    /// An mp4. GIFs are mp4s that loop muted; they come without a poster or size.
    Video { url: String, poster: String, width: u32, height: u32, gif: bool },
    /// An embedded YouTube/other video: poster only, opens in the browser.
    Embed { url: String, poster: String, width: u32, height: u32 },
    /// A text block ("Kiedy chcesz…"), red and/or large like on the site.
    Text { text: String, red: bool, large: bool },
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Comment {
    pub id: String,
    pub user: User,
    pub time_ago: String,
    pub text: String,
    pub score: i64,
    /// Hidden by the site for signed-out users ("offensive").
    pub hidden: bool,
    pub removed: bool,
    pub media: Vec<CommentMedia>,
    pub replies: Vec<Comment>,
}

/// An image or GIF attached to a comment.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct CommentMedia {
    /// Image, or the GIF's poster ("" when there is none).
    pub image: String,
    /// The GIF/video mp4, or "".
    pub video: String,
    pub width: u32,
    pub height: u32,
}

/// The post pane's header: the post's own page.
#[derive(Clone, Debug, Default)]
pub struct PostDetail {
    pub post: Post,
    /// "13 gru 2026, 20:16"
    pub date: String,
}

#[derive(Clone, Debug, Default)]
pub struct Comments {
    pub total: u32,
    pub items: Vec<Comment>,
    pub next_page: Option<u32>,
}

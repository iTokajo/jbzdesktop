//! Sample data for `--demo`: every screen with no network and no account.
//! All posts, users and comments are invented; images are `demo:` placeholders
//! (drawn as coloured tiles with a caption), so no site content is bundled.

use crate::api::Filters;
use crate::model::*;

const TITLES: [&str; 12] = [
    "Kiedy szef mówi, że w piątek „tylko szybki call”",
    "Mechanik oglądający moje auto",
    "Dron vs. bocian: kto ma pierwszeństwo?",
    "Gif dnia: kot odkrywa grawitację",
    "Poniedziałek, 7:59",
    "Polska złota jesień w pigułce",
    "Kiedy kolega mówi, że zna skrót",
    "Ostatni dzień urlopu",
    "Mama: masz w domu jedzenie",
    "Ten moment, gdy wifi łapie w kiblu",
    "Babcia na Messengerze",
    "Wymiana opon na zimę",
];
const CAPTIONS: [&str; 6] = [
    "PIĄTEK, 15:58\n\n\n„TO ZAJMIE PIĘĆ MINUT”",
    "WYMIANA KLOCKÓW\n\n\n1899 ZŁ + ROBOCIZNA",
    "ZNAM SKRÓT\n\n\n3 GODZINY PÓŹNIEJ",
    "MAMO, KUPMY PIZZĘ\n\n\nMAMY JEDZENIE W DOMU",
    "KIEDY WIFI ŁAPIE\n\n\nTYLKO W ŁAZIENCE",
    "PONIEDZIAŁEK 7:59\n\n\nKAWA JESZCZE NIE DZIAŁA",
];
const CATS: [(&str, &str, &str, &str); 6] = [
    ("Humor", "humor", "Memy", "humor-memy"),
    ("Motoryzacja", "motoryzacja", "Memy", "motoryzacja-memy"),
    ("Humor", "humor", "Video", "humor-video"),
    ("Rozrywka", "rozrywka", "Gry", "gry"),
    ("Polityka", "polityka", "Humor", "polityka-humor"),
    ("Humor", "humor", "Screeny", "humor-screeny"),
];
const PEOPLE: [(&str, &str); 6] = [
    ("kawa_bez_cukru", "#8BD82B"),
    ("Brzozowy_Marek", "#f0cc00"),
    ("leniwy_kot", "#e34b4b"),
    ("Zenek1990", "#8BD82B"),
    ("ogórek_kiszony", "#e34b4b"),
    ("pan_od_wuefu", "#5bc0de"),
];
const COLORS: [&str; 6] = ["e2c27a", "8fb3d9", "a7c587", "e0a07a", "9aa7e6", "d995b1"];

fn image(n: usize, h: u32) -> Media {
    Media::Image { url: format!("demo:{}:{}", COLORS[n % 6], CAPTIONS[n % 6]), width: 600, height: h }
}

fn sample_post(n: usize) -> Post {
    let (c, cs, s, ss) = CATS[n % CATS.len()];
    let media = match n % 6 {
        0 => vec![image(n, 420)],
        1 => vec![Media::Text { text: "Kiedy pytasz, czy to drogie:".into(), red: true, large: true }, image(n, 260)],
        2 => vec![Media::Video { url: "demo:".into(), poster: format!("demo:{}:DRON VS. BOCIAN", COLORS[1]), width: 1280, height: 720, gif: false }],
        3 => vec![Media::Video { url: "demo:".into(), poster: String::new(), width: 0, height: 0, gif: true }],
        4 => vec![image(n, 300), image(n + 1, 220)],
        _ => vec![Media::Text { text: "Czym się bawi kot neurologa? Kłębkiem nerwów.".into(), red: false, large: true }],
    };
    let (who, color) = PEOPLE[n % PEOPLE.len()];
    Post {
        id: format!("{}", 9000 + n),
        title: TITLES[n % TITLES.len()].into(),
        url: format!("{}/obr/{}/demo", crate::api::SITE_URL, 9000 + n),
        category: Some((c.into(), cs.into())),
        subcategory: Some((s.into(), ss.into())),
        time_ago: format!("{} godz.", 1 + n * 2),
        comments: (n as u32 * 17) % 120 + 3,
        score: ((n * 389) % 2400 + 40) as i64,
        coins: Coins { wyp: (n % 3 == 0) as u32, gold: (n * 7 % 22) as u32, silver: (n * 3 % 9) as u32, stone: (n % 5) as u32 },
        media,
        author: Some(User { name: who.into(), slug: who.to_lowercase(), avatar: String::new(), color: color.into() }),
        tags: ["praca", "humor", "piątek"].iter().map(|t| Tag { id: "1".into(), slug: t.to_string(), name: t.to_string() }).collect(),
    }
}

pub fn feed(route: &Route, next: Option<&str>, f: &Filters) -> Feed {
    std::thread::sleep(std::time::Duration::from_millis(250));
    let page: usize = next.and_then(|n| n.parse().ok()).unwrap_or(1);
    let offset = match route {
        Route::Queue => 3,
        Route::Top(_) => 2,
        Route::Category { .. } | Route::Tag { .. } | Route::User { .. } => 5,
        _ => 0,
    };
    let mut posts: Vec<Post> = (0..6).map(|i| sample_post(offset + (page - 1) * 6 + i)).collect();
    if f.hide_politics {
        posts.retain(|p| !p.in_category("polityka"));
    }
    let mut feed = Feed { posts, next: (page < 4).then(|| (page + 1).to_string()), ..Default::default() };
    if let Route::Search(_) = route
        && page == 1
    {
        feed.tags = ["kot", "śmieszny kot", "biały kot", "zabawny kot", "koty"]
            .iter()
            .enumerate()
            .map(|(i, t)| Tag { id: (369 + i).to_string(), slug: t.replace(' ', "-"), name: t.to_string() })
            .collect();
        feed.users = PEOPLE[..3]
            .iter()
            .map(|(n, c)| User { name: n.to_string(), slug: n.to_lowercase(), avatar: String::new(), color: c.to_string() })
            .collect();
    }
    feed
}

pub fn post(url: &str) -> PostDetail {
    std::thread::sleep(std::time::Duration::from_millis(150));
    let n: usize = url.split('/').rev().nth(1).and_then(|s| s.parse().ok()).map(|id: usize| id.saturating_sub(9000)).unwrap_or(0);
    PostDetail { post: sample_post(n), date: "13 gru 2026, 12:41".into() }
}

fn comment(i: usize, text: &str, replies: Vec<Comment>) -> Comment {
    let (who, color) = PEOPLE[i % PEOPLE.len()];
    Comment {
        id: i.to_string(),
        user: User { name: who.into(), slug: who.to_lowercase(), avatar: String::new(), color: color.into() },
        time_ago: format!("{} godz.", 1 + i % 5),
        text: text.into(),
        score: (87 - i as i64 * 9).max(0),
        hidden: false,
        removed: false,
        media: Vec::new(),
        replies,
    }
}

pub fn comments(_post: &str, sort: &str) -> Comments {
    std::thread::sleep(std::time::Duration::from_millis(200));
    let mut hidden = comment(4, "", vec![]);
    hidden.hidden = true;
    let mut with_img = comment(3, "Kamerka wyłączona, mikrofon wyłączony, ja wyłączony.", vec![]);
    with_img.media.push(CommentMedia { image: format!("demo:{}:[ gif ]", COLORS[4]), video: String::new(), width: 320, height: 180 });
    let mut items = vec![
        comment(
            1,
            "U nas „szybki call” trwał do 18:30 i skończył się kolejnym callem w poniedziałek.",
            vec![comment(2, "@Brzozowy_Marek klasyk, i jeszcze „kto zrobi notatkę?”", vec![])],
        ),
        with_img,
        hidden,
        comment(5, "Najgorsze jest „widzicie mój ekran?” przez pierwsze 10 minut.", vec![]),
        comment(6, "Pozdrawiam wszystkich, którzy czytają to na callu.", vec![]),
    ];
    if sort == "newest" {
        items.reverse();
    }
    Comments { total: 7, items, next_page: None }
}

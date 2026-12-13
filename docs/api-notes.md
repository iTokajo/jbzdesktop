# jbzd.com.pl: API notes (recon 2026-12-13)

No official API. The site is server-rendered HTML (Laravel + Vue islands).
Feeds are HTML; comments and search are JSON endpoints the site's own JS calls.
All of it works signed out with a plain `curl` and an honest User-Agent; no
cookies, CSRF or special headers needed for reading.

## Feeds (HTML)

| Screen | URL | Next page |
|---|---|---|
| Home ("Strona główna") | `/` | `/str/2`, `/str/3`… |
| Top (Top+ filter) | `/?date-preset=6h|12h|24h|48h|7d` | `/str/2?date-preset=24h` |
| Waiting ("Oczekujące") | `/oczekujace` | `/oczekujace/2` |
| Category ("Działy") | `/<slug>` e.g. `/humor`, `/humor-memy` | `/humor/2` |
| Tag | `/tag/<id>/<slug>` | `/tag/18/humor/2` |
| User | `/uzytkownik/<slug>` | `/uzytkownik/<slug>/2` |
| Random ("Losowe") | `/losowe` | **403 → login page when signed out** |
| Mikroblog | `/mikroblog/gorace` | **signed in only** ("Zaloguj się, aby zobaczyć mikroblog") |

Paging: read `href` of `a.pagination-next` (absent on the last page). 12 posts per page.

Each post is `<article class="article" data-content-id="ID">`:
- title: `.article-title h2 a` (text, href = `/obr/<id>/<slug>`)
- badges: `<content-badges-view :model-badge='{"gold":9,"silver":2,"stone":3,"wyp":1}'>`
- category: `a.article-category-parent` (+ `a.article-category` subcategory), href = slug
- time: `span.article-time` text ("14 godz.") and `data-date="2026-12-13 06:56:07"` (Europe/Warsaw)
- comments count: `.article-title-comments-count span`
- score: `<vote ... :score="580">`
- media, in order, inside `.article-container`:
  - image: `img.article-image` with `width`/`height` attrs (600 wide; `normal` size). `original` = same path with `/normal/` → `/original/`.
  - several images (gallery-like stacks): several `.article-media-image` in `.article-elements`
  - video / gif: `<videoplyr video_url='https://i1.jbzd.com.pl/…mp4' :options='{"poster":null,…}'>`
  The feed has no poster for gifs (`mp4-gif`); uploaded videos (`mp4`) have one in
  the JSON (`media[].params.image`, `image_width`/`image_height`, `duration`).
  - text block: `.article-description` (classes `large red image` etc.) with simple HTML (`<b>`, `<span style="color:#de2127">`)
- author is NOT in the feed HTML (avatar is a default placeholder); it is in the detail page's ld+json.

## Post page (HTML)

`/obr/<id>/<slug>`: same article markup plus tags (`a[href*="/tag/"]` → `#name`)
and an `application/ld+json` block (`DiscussionForumPosting`: author name/url,
datePublished, image original, commentCount, like count).

## Comments (JSON)

`GET /comment/content/listing/<id>?page=1&per_page=50&sort=newest|best`
Headers: `Accept: application/json`, `X-Requested-With: XMLHttpRequest` (what the
site's JS sends). Rules found by replaying:
- `per_page` must be >= 10, otherwise 422 (with X-Requested-With) or a bare 404.
- Responses are flaky at the edge: the same URL sometimes returns a JSON
  `{"message":""}` 404 and then 200 a second later. Retry once after ~1 s;
  keeping the `jbzdy_session` cookie from the first page load also helped.
Response:
`{status, total_count, pagination:{current_page,last_page,next_page_url,data:[…]}}`
Comment: `id, comment (text), score, created_at, date_since ("12 min."), offensive,
removed, user{name, color (nick colour!), avatar_url.small, is_premium}, media[] (type
"image"/"mp4-gif", media.video/media.image URLs), children[] (replies, same shape), badge`.
Comments flagged `offensive: true` have `comment: "----"` when signed out (the site
shows "Zaloguj się aby zobaczyć komentarz").

## Search (JSON)

`GET /search/<type>?page=N&per_page=N&phrase=Q`, type = `content-media` (posts),
`tags`, `users`. Response `{status, values:[…], meta:{current_page, has_more_pages}}`.
Post values are full content objects: `id, title, type (image|video|article|…), url,
plus, comments_count, published_at, user{name,color,avatar_url}, tags[], media[]
(params.description is BBCode for text posts: [color=#..][size=3][b]…), search_excerpt`.

## Feed filters (signed out)

- Type ("Filtruj"): `?type[]=video&type[]=mp4-gif&type[]=image&type[]=article` (works signed out).
- Date ("Top+"): `?date-preset=6h|12h|24h|48h|7d`, or `?from=YYYY-MM-DD&to=YYYY-MM-DD`.
- "Polityka" mute and "AI" hide are account settings (signed in only). Signed out, the
  app can hide categories `polityka*` itself; AI marking is only in the JSON (`ai_generated`).
- Phrase filter in "Filtruj" is premium-only.

## Media

`i1.jbzd.com.pl` images and mp4s load with the app's own User-Agent
(`jbzdesktop/x.y`) and no Referer: 200 / 206. Images are `contents/YYYY/MM/normal/<f>`
(600 px wide); `small/` and `original/` exist too. Some memes are very tall (the site
collapses posts over 2500 px with "Obrazek zwinięty kliknij aby rozwinąć").

## Categories ("Działy")

From the nav dropdown (parent → children):
Humor (Memy, Dowcipy, Pasty, Czarny Humor, Video, Komiksy, Screeny, Templatki) ·
Motoryzacja (Memy, Dyskusje, Ciekawostki) · Wiedza (Historia, Astronomia, Wojsko) ·
Świat (Ciekawostki, Wiadomości, Podróże) · Sport (Piłka nożna, Formuła 1, Siatkówka, Skoki) ·
Polityka (Humor, Informacje, Dyskusje) · Technologia (PC, Konsole, Elektronika, Kryptowaluty) ·
Inwestycje · Rozrywka (Gry, Filmy, Muzyka, Metale, Planszówki) · plus Wojna, WTF, Pytanie, Kitchen…

## Auth

Login is a form with reCAPTCHA (key in `l_vars.recaptcha`) and optional 2FA →
the app can't do the login itself. Option for later: the user pastes the
session cookie (`laravel_session` + `remember_web_*`/XSRF) from their browser.
Voting (`/content/vote/`), favourites, comments, badges ("dzidy") all need sign-in.

## Terms (regulamin, 2024-10-01 PDF)

No clause against third-party clients or automated reading. §6.1.1: use the
service without disrupting it ("w sposób niezakłócający jego funkcjonowania,
w szczególności poprzez użycie określonego oprogramowania") → modest request
rates: one page at a time, images cached on disk. §2.3: the name, concept,
graphic look and graphic elements are protected → inspired-by design only, no
logo, coin art or wordmark. The site is funded by ads + premium; the app shows no
ads, which is the user's call (asked in the interview).

# Design

Dark, dense, single-column feed, top bar.

| Token | Value |
|---|---|
| page bg | `#252525` |
| top bar | `#181818`, 46 px, white 14 px links with icons |
| post title bar / details bar | `#1f1f1f`, title 17 px bold white, details 12 px `#777` |
| category links | white 12 px "Rozrywka > Gry" |
| action buttons (comment, vote) | `#181818`, 51×45, radius 2 |
| primary / accent | `#c03e3f` (red: "Dodaj", "następna strona" 50 px bar, vote "+" button) |
| secondary button | `#3c3c3c` radius 4, 12 px bold ("Top+", "Filtruj") |
| sidebar panel | `#313131` |
| "more" bar | `#141414` bold white |
| text red in posts | `#de2127` |
| font | Open Sans 14 px (regular/bold), the site serves the TTFs (OFL) |
| radius | 0 for posts, 2–4 for buttons |
| content column | ~600 px images, 40 px avatar left gutter, action column right of the image |

Layout: post = [40px avatar] [title bar + badges / details bar / full-width image(s)] [vertical
action column: badges, comment, +score, red "+"]. Comments: avatar 30 px, nick in the
user's own colour, time in grey, score on the right. Pagination: big red "następna strona" bar.
Badges ("dzidy"): wyp (red), gold, silver, stone coin icons with counts.

## Is there a JSON feed API? (checked 2026-12-13, no)

- The site's JS (`/js/app.js`) never requests a feed; feeds are server-rendered.
  Its JSON calls: comments, search, favourites, notifications, PMs, ranking, votes.
- Feed URLs with `Accept: application/json` + `X-Requested-With` still return HTML.
- `api.jbzd.com.pl` is the same Laravel app with its own route table. `/app/<x>`
  answers 500 for any `x` and `/app/<a>/<b>` answers 404: probably the iOS app's
  API, which needs whatever the app sends. Not usable without capturing the app's traffic.
- Public jbzd tools on GitHub (e.g. sernik77/JebZ.sh, dzidostats/jbzd_ranking) also
  parse `/str/N` HTML for memes. Their JSON endpoints, useful for M2:
  `POST /comment/vote/<id>`, `POST /badge/comment/give/<id>`, `POST /content/vote/<id>`,
  `GET /user/notification/listing?page=1&per_page=N`, `GET /ranking/get?page=N`,
  `GET /comment/user/listing/<user_id>?…`, all with `X-CSRF-TOKEN` + `X-Requested-With`
  and the session cookie.

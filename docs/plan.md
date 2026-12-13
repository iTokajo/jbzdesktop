# jbzdesktop plan

Approved design for the desktop app of https://jbzd.com.pl. This is the build checklist:
tick items as they are done, and update the plan first when something changes.

Status: **approved 2026-12-13** (with sign-in moved into M1)

## Summary

jbzdesktop is an unofficial native desktop client for jbzd.com.pl, the Polish meme
site, for people who scroll it on a computer. It looks like the site: dark, dense
posts with title bars, coin counts ("dzidy") and the red "+" button. It uses
the window better: the Działy tree is always visible on the left, and a clicked post
opens with its comments in a pane on the right, so you keep your place in the feed.
Videos and GIFs play inline. It shows no ads, banners or promos. It is one small Rust
binary (Slint, software renderer), not a browser.

## Screens

| Screen | Route | Layout | Data | Actions |
|---|---|---|---|---|
| Główna | `Nav("main")` | post feed (custom post rows) | `/` → `/str/N` (HTML) | open post, open category/tag/user, play video, infinite scroll |
| Oczekujące | `Nav("queue")` | post feed | `/oczekujace` → `/oczekujace/N` | same |
| Top | `Nav("top")` | post feed + preset chips (Nowe/6h/12h/24h/48h/7d) | `/?date-preset=24h` → `/str/N?date-preset=…` | change preset (remembered) |
| Dział | `Category(slug)` | post feed | `/<slug>` → `/<slug>/N` | same |
| Tag | `Tag(id/slug)` | post feed | `/tag/<id>/<slug>` → `…/N` | same |
| User | `User(slug)` | post feed | `/uzytkownik/<slug>` → `…/N` | same |
| Search | `Search(q)` | tag chips + user row + post feed | `/search/tags`, `/search/users`, `/search/content-media` (JSON) | open tag/user/post, more results |
| Post pane | `Item(id)` in the right pane | post header + tags + comment thread | `/obr/<id>/<slug>` (HTML, ld+json) + `/comment/content/listing/<id>` (JSON) | najlepsze/najnowsze, open author/tag, images/GIFs in comments, open in browser, close pane |
| About | dialog | | | open website, Slint attribution |

Post row (feed): avatar letter tile · title bar (title + coin counts) · details bar
(Dział › Poddział, time, comment count) · media elements in order (image at its own
aspect ratio, full 600 px wide, very tall images collapsed at ~2500 px with a "rozwiń"
bar; video/GIF player; red/bold text blocks) · action column (coins, comments, +score;
the red "+" is shown but needs sign-in → M2).

## Navigation

- **Top bar** (`#181818`, 46 px, macOS inline title bar): back, reload, app name,
  tabs **Główna · Oczekujące · Top**, search field (searches tags, users and posts),
  About.
- **Sidebar** (200 px): "Działy" tree: Wszystko, then the site's parent categories,
  expandable to subcategories (Humor › Memy, Dowcipy, Pasty, …).
- **Feed column**: header with breadcrumb and filter chips (Top+ presets, type filter,
  Polityka hide).
- **Post pane** (right, ~380 px): opens on clicking a post (title/comments button),
  closes with Esc or ✕. When the window is too narrow for the three columns, the pane
  overlays the feed.
- Back stack covers feed screens; the pane has its own state.
- Keyboard: ⌘/Ctrl+F or L search, ⌘/Ctrl+R reload, ⌘/Ctrl+[ or Backspace back, Esc
  close pane, J/K page down/up (stepping post by post: M3), Space play/pause or page down.

## Look

From the design capture (`docs/api-notes.md#design`, screenshots in `docs/design/`).

| Token | Value |
|---|---|
| `bg` (page) | `#252525` |
| `bar-bg` (top bar), action buttons | `#181818` |
| `panel` (post title/details bars, post pane) | `#1f1f1f` |
| sidebar | `#1b1b1b`, selected `#313131` with a red left edge |
| `accent` | `#c03e3f` (selected tab underline, red "+", chips that are on, progress) |
| secondary button | `#3c3c3c`, radius 4, 12 px bold |
| text / dim | `#ffffff` / `#777777`, comment text `#d6d6d6` |
| red text in posts | `#de2127` |
| font | Open Sans 400/700 (OFL, embedded), 14 px base, post titles 17 px bold |
| radius | 0 for posts, 2 for action buttons, 4 for chips |
| widget style | `fluent-dark` |

Site components carried over: post title bar with coin counts, details bar, vertical
action column, red/bold text blocks, comment rows with nick colours (the API gives each
user's colour), "najlepsze / najnowsze" switch. Original: app name and wordmark
("jbz**desktop**" in text, no logo), own coin dots (no site artwork), own icon.

Mockups (approved reference): `docs/mockups/1-feed-and-comments.html`,
`2-top-filters-video.html`, `3-search.html` (+ `.png`).

## Differences from the site

- **Hidden:** ads, premium promos and banners, cookie wall, "Polecamy" sidebar, footer,
  sign-in box, "Dodaj" (upload).
- **Changed:** pages → infinite scroll (the site's "następna strona" is kept as the
  paging source); posts open in a side pane instead of a new page; Działy as a
  permanent sidebar tree instead of a dropdown; search shows tags, users and posts on
  one page.
- **Added:** hide Polityka without an account (client-side, by category); Top preset
  remembered; keyboard navigation (J/K, Space); remembers window size, last screen and
  filters.

## Desktop integration

- macOS inline title bar, window size and last screen restored.
- Keyboard shortcuts (above).
- Open in browser for anything not native (post page, upload, account).
- No notifications or tray (not a messaging site).

## Not included

- **Dodaj (upload), Mikroblog posting, PMs, premium, coin/dzida buying:** browser only.
- **Losowe, Mikroblog, hidden ("offensive") comments, voting, favourites:** need sign-in → M2.
- **Polls, "Polityka"/"AI" account filters:** account settings → M2 (Polityka is hidden locally in M1).
- **AI-content hiding signed out:** the feed HTML has no AI flag; M2 can use the account setting.

## Sign-in (decided after recon)

The site's login is a plain `POST /auth/login {login, password}` with a CSRF token from
the page. **No reCAPTCHA on login** (reCAPTCHA is only on register, password reset and
phone verification), and 2FA is `POST /auth/tfa/verify {token}`. So the app gets a
**native sign-in dialog**: you type nick/e-mail and password into the app (sent only
to jbzd.com.pl over HTTPS, never stored), then the 2FA code if enabled. The app keeps
only the session cookies, in its config file (0600). No browser window needed.

## Milestones

### M1: browse (signed out), themed, with video
- [x] Theme tokens, Open Sans, top bar tabs, Działy sidebar tree, macOS title bar
- [x] HTML feed parser (posts, media elements, coins, paging) with tests on saved pages
- [x] Post rows: title bar, details bar, images at their own aspect, tall-image collapse, text blocks, action column
- [x] Główna, Oczekujące, Top (+ presets), Działy, tags, user feeds; infinite scroll
- [x] Post pane: header (author from ld+json, tags), comment thread (best/newest, replies, nick colours, comment images/GIFs), retry on flaky 404
- [x] Search: tags, users, posts (JSON)
- [x] Filters: type chips, hide Polityka (local), remembered
- [x] Inline video/GIF with libmpv (software render; click to play; videos with sound and controls, GIFs loop muted), app still works without libmpv. GIF autoplay on scroll: moved to M3
- [x] `--demo` covers every screen with invented sample posts
- [x] About (unofficial, Slint attribution), original icon
- [x] Native sign-in dialog (+2FA), session cookies in config (0600), sign out; signed-in requests show hidden comments and Losowe. Login verified by the user (no 2FA on that account; the 2FA step follows the site's `#auth-module-tfa` page, untested)
- [x] Działy menu read from the site's pages (signed in: +18 działy, marked like on the site)
- [x] Verified on macOS (demo + live) against the site screenshots and mockups: feeds, Top, działy, tag feed, type filter + page 2, infinite scroll (memory flat ~200 MB), post pane, comment sort, inline video, search (demo), Back, About. Not verified live: sign-in, "Więcej komentarzy", tall-image expand, user feed

### M2: personal features
- [ ] Mikroblog (read)
- [ ] Vote "+" on posts and comments, favourites
- [ ] Account filters (Polityka, AI) synced with the site

### M3: extras
- [ ] GIFs autoplay (muted) when they scroll into view; J/K step post by post
- [ ] Save image / copy link / copy image
- [ ] Notifications count from the site (if signed in)
- [ ] Linux and Windows video (libmpv bundling), packaged and tested

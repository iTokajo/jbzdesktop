# jbzdesktop

Native desktop client for https://jbzd.com.pl in Rust + Slint (software renderer). Made with the
`desktopify-anything` skill; its `references/` hold the full conventions.

## Layout

- `src/api.rs`: the only code that knows the site. Feeds are HTML (`parse_feed`, `<article>` blocks;
  there is no JSON feed API, see `docs/api-notes.md`), comments and search are JSON, sign-in is the
  site's `POST /auth/login` + session cookie. Returns `model` types.
- `src/model.rs`: `Route`, `Feed` → `Post` → `Media` (image/video/embed/text), `Comment`, `PostDetail`.
- `src/main.rs`: `App` (UI thread, Rc/RefCell) + `Ctx` (Arc, shared with worker threads), back stack,
  feed rows, post pane, inline video, sign-in. Feed images load when rows appear (`post_visible`) and
  are dropped far away, so infinite scroll stays at ~200 MB.
- `src/mpv.rs`: libmpv loaded at run time, software render API (from the framebox video app).
- `src/demo.rs`: sample data for `--demo`. Keep it in step with new UI.
- `src/thumbs.rs`: image download + disk cache + crop/resize to display size.
- `src/config.rs`: JSON settings, atomic writes, 0600.
- `ui/app.slint`: all UI. Row kinds/heights are a contract with `main.rs`.

## Rules

- The UI is inspired by https://jbzd.com.pl: colors, type, density and layout come from the site
  (`Theme` in `ui/app.slint`, style in `build.rs`; see the skill's `references/design.md`).
  Compare with the site's screenshots in `docs/design/` after UI changes. No logos or copied artwork.

- Never block the UI thread: network/disk on `std::thread::spawn`, results back via `with_app`.
- Check the `epoch` counter (feed) or `pane_epoch` (post pane) before applying async results.
- Every clickable custom component needs `accessible-role`, `accessible-label` and
  `accessible-action-default` (background clicks in tests and screen readers use them).
- Parser check against real pages: save pages with curl, then
  `JBZD_PAGES=a.html:b.html cargo test real_pages -- --ignored --nocapture`.
- No async runtime, no webview. New dependencies only when the std library + ureq can't do it.
- After every change: `cargo build`, `cargo test`, and run `--demo`; check the screen.
- Secrets (OAuth clients, API keys, cookies) never go in git; see `.gitignore` and `build.rs`.

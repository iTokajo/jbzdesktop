# jbzdesktop

Native desktop client for https://jbzd.com.pl in Rust + Slint (software renderer). Made with the
`desktopify-anything` skill; its `references/` hold the full conventions.

## Layout

- `src/api.rs`: the only code that knows the website's endpoints. Returns `model` types.
- `src/model.rs`: Page → Section → Item, plus `Route`. Extend these; don't bypass them.
- `src/main.rs`: `App` (UI thread, Rc/RefCell) + `Ctx` (Arc, shared with worker threads), back stack, rendering rows.
- `src/demo.rs`: sample data for `--demo`. Keep it in step with new UI.
- `src/thumbs.rs`: image download + disk cache + crop/resize to display size.
- `src/config.rs`: JSON settings, atomic writes, 0600.
- `ui/app.slint`: all UI. Row kinds/heights are a contract with `main.rs`.

## Rules

- The UI is inspired by https://jbzd.com.pl: colors, type, density and layout come from the site
  (`Theme` in `ui/app.slint`, style in `build.rs`; see the skill's `references/design.md`).
  Compare with the site's screenshots in `docs/design/` after UI changes. No logos or copied artwork.

- Never block the UI thread: network/disk on `std::thread::spawn`, results back via `with_app`.
- Check the `epoch` counter before applying async results.
- No async runtime, no webview. New dependencies only when the std library + ureq can't do it.
- After every change: `cargo build`, `cargo test`, and run `--demo`; check the screen.
- Secrets (OAuth clients, API keys, cookies) never go in git; see `.gitignore` and `build.rs`.

# jbzdesktop

A small, fast, native desktop app for [jbzd.com.pl](https://jbzd.com.pl), for macOS, Linux and Windows.
Written in Rust with [Slint](https://slint.dev); no webview, no Electron.

Not affiliated with or endorsed by jbzd.com.pl.

![jbzdesktop: the Działy sidebar, the feed and the post pane with comments](docs/screenshot.png)

<sub>Screenshot from `--demo` mode: the posts, users and comments are invented placeholders.</sub>

## Features

- The site's look: dark posts with title and details bars, coin counts, the red "+" and the action column
- Główna, Oczekujące, Top (6h, 12h, 24h, 48h, 7d), every dział and poddział in a sidebar tree, tag and user feeds
- Infinite scroll instead of "następna strona"
- Post pane beside the feed: author, date, tags and the full comment thread (najlepsze / najnowsze, replies, nick colours, images and GIFs in comments)
- Search: tags, users and posts on one page
- Filters: post types (obrazki, video, gify, tekst), and hide Polityka without an account
- Inline video and GIFs, click to play (libmpv, bundled in the macOS app); YouTube embeds open in the browser
- Very tall memes collapse at 1600 px with "rozwiń", like on the site
- Native sign-in (login + password + 2FA code); only the session cookie is kept (0600), never the password. Signed in: Losowe and the comments the site hides from guests (not yet tested with a real account)
- No ads, banners, promos or cookie walls

Keyboard: <kbd>Ctrl/⌘ L</kbd> search, <kbd>Ctrl/⌘ R</kbd> reload, <kbd>Backspace</kbd> or <kbd>Alt ←</kbd> back, <kbd>J</kbd>/<kbd>K</kbd> page down/up, <kbd>Space</kbd> play/pause or page down, <kbd>Esc</kbd> close the post pane.

Video: the macOS bundle includes libmpv (and the GPL-licensed mpv/ffmpeg libraries it needs, from Homebrew; mind their license if you redistribute the app). Running from source, or on Linux/Windows, install mpv yourself (`brew install mpv`, `apt install libmpv2`, or put `libmpv-2.dll` next to the .exe).

Demo sign-in: in `--demo`, any login signs in; the password `2fa` shows the code step.

## Build

You need a recent stable [Rust](https://rustup.rs) toolchain.

```sh
cargo run --release
cargo run --release -- --demo   # sample data, no network or sign-in
```

On Linux, install the development packages first (Debian/Ubuntu names):

```sh
sudo apt install pkg-config libdbus-1-dev libfontconfig1-dev libxkbcommon-dev libwayland-dev
```

## Package

```sh
scripts/bundle-macos.sh   # macOS: target/release/jbzdesktop.app (--universal for Intel too)
scripts/build-docker.sh   # Linux x86_64 + Windows x64 in Docker (works from a Mac)
scripts/package.sh        # zips/tarballs into dist/
```

Icons: `scripts/make-icons.py --from art.png` (or `--letter X --color '#hex'`) regenerates `assets/icon/`.

## Where things are stored

| | macOS | Linux | Windows |
|---|---|---|---|
| Settings and sign-in | `~/Library/Application Support/jbzdesktop` | `~/.config/jbzdesktop` | `%APPDATA%\jbzdesktop` |
| Image cache | `~/Library/Caches/jbzdesktop` | `~/.cache/jbzdesktop` | `%LOCALAPPDATA%\jbzdesktop` |

Sign-in data is stored only on your computer, readable by your user only.

## Status

Early beta. Builds are unsigned: on macOS open the app with right-click → Open the first time, and on Windows choose **More info → Run anyway** if SmartScreen warns.

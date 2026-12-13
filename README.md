# jbzdesktop

A small, fast, native desktop app for [jbzd.com.pl](https://jbzd.com.pl), for macOS, Linux and Windows.
Written in Rust with [Slint](https://slint.dev); no webview, no Electron.

Not affiliated with or endorsed by jbzd.com.pl.

## Features

- __FEATURES__

Keyboard: <kbd>Ctrl/⌘ L</kbd> search, <kbd>Ctrl/⌘ R</kbd> reload, <kbd>Backspace</kbd> or <kbd>Alt ←</kbd> back, <kbd>Esc</kbd> close dialogs.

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

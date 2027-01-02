# Serenity

A Jellyfin desktop app that plays everything through mpv. It runs on Linux and Windows. It's a small personal project, so prefer the simplest change that works.

[DEVELOPMENT.md](DEVELOPMENT.md) has the setup, the commands and what each file does.

## Where the project is heading

- `main` is version 2: Rust, with Qt Quick for the screens and libmpv drawing the video inside Serenity's own window. Each change is a pull request into `main`.
- Version 1 was Electron, with mpv in its own window. It's finished, and its code is under the `v1.6.0` tag.

## Before you finish a change

- Run `cargo test`, which plays a short video through the real mpv, and `cargo clippy --all-targets`, which shouldn't warn about anything new.
- Run `cargo build --release` after a change to `app`. Mistakes in QML only show once the app opens, so open it too: `./target/release/serenity`.
- GitHub runs the tests and builds the app on every pull request. A merge that raises `version` in `Cargo.toml` also publishes it to everyone, so only raise it when that's the point.
- A bug fix comes with a test that fails without it. `core/tests/common/mod.rs` stands in for a server, and `core/tests/reliability.rs` is where most of them go.
- Update `README.md` or `DEVELOPMENT.md` when something they describe changes.

## Decided already

Don't suggest or build these: light mode, HDR, transcoding, offline downloads, Live TV, music, phone or TV versions, or more than one server or user at a time.

## Code Review Rules

### Secrets and privacy

- This repo is public. No real server addresses, tokens, keys or personal details, including in tests, examples and logs.
- The Jellyfin token never reaches the screens, a command line, a web address or a log. Only `core` may hold it. mpv gets it as a header, never as part of an address.
- Tokens are encrypted on disk by the system's password store, or not saved at all. The password is never saved.
- No new outside service, tracking or telemetry.

### Your place in a title

- The final position is written to disk before it's sent to Jellyfin, and stays there until Jellyfin accepts it.
- An older position never overwrites a newer one, including after a reconnect or on another device.
- Leaving a title early never marks it watched. mpv also reports "end of file" when the server drops, so that alone doesn't mean it finished.
- Only say that a place was saved when it was.
- Late events from the previous title never change the current one.

### Saved data

- Settings and waiting updates are written to a new file and then renamed, so a crash can't leave half a file.
- Waiting updates belong to one server and account, and are never sent to another.
- Settings from an older version still load.

### Jellyfin, AniList and mpv

- Jellyfin counts time in ticks, 10,000 per millisecond. Convert only in `core/src/jellyfin.rs`.
- Sign in with the `Authorization` header only. Jellyfin 12 turned off the older ways.
- AniList skips anything it can't match with confidence. Marking the wrong show is worse than marking none.
- Styled (ASS) subtitles are kept as they are and picked before plain ones in the same language.

### Updates

- An update only replaces the installed copy after its checksum matches and it has run once with `--version`. Anything that fails leaves the old copy working. On Windows, a new version only ever adds a folder.
- A version like `2.1.0-alpha.1` is published as a pre-release, and only copies that are a pre-release themselves install it. Anything else goes to everyone.
- The packages, folders and programs keep the name `serenity-rust`, although the app is called Serenity. Installed copies look for those names, and would stop updating.

### Licenses

- Serenity is MIT. Don't copy in GPL code, including from Plezy or other Jellyfin apps.

### How it's put together

- `core` knows nothing about Qt, and `core/src/api.rs` is the only door between it and the screens.
- Keep C++ to what Qt and libmpv need. Everything else is Rust or QML.
- Network, disk and mpv calls never block the thread that draws the window.
- mpv runs inside the app, so a crash in it closes Serenity. The position has to be safe on disk before that can happen.

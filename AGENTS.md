# Serenity

A Jellyfin desktop app for Windows and Linux that plays everything through mpv. It's a small personal project, so prefer the simplest change that works.

[DEVELOPMENT.md](DEVELOPMENT.md) has the setup, the commands and what each file does.

## Where the project is heading

- `main` is version 1: Electron, React and TypeScript, with mpv in its own window.
- Version 2 is a rewrite in Rust, with Qt Quick for the screens and libmpv drawing the video inside Serenity's own window. It isn't in this repo yet.
- Until it lands, version 1 gets fixes, not big new features or refactors.

## Before you finish a change

- Run `npm run typecheck` and `npm test`. The tests need mpv installed. GitHub only runs them after a merge to `main`, not on pull requests.
- A bug fix comes with a test that fails without it. `test/fake-jellyfin.ts` stands in for a server.
- Update `README.md` or `DEVELOPMENT.md` when something they describe changes.

## Decided already

Don't suggest or build these: light mode, HDR, transcoding, offline downloads, Live TV, music, phone or TV versions, or more than one server or user at a time.

## Code Review Rules

### Secrets and privacy

- This repo is public. No real server addresses, tokens, keys or personal details, including in tests, examples and logs.
- The Jellyfin token never reaches the page, a command line, a web address or a log. In version 1, only `src/main` may hold it, and `src/preload` is the page's only way in.
- Tokens are encrypted on disk. The password is never saved.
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

- Jellyfin counts time in ticks, 10,000 per millisecond. Convert only where Serenity talks to Jellyfin.
- Sign in with the `Authorization` header only. Jellyfin 12 turned off the older ways.
- AniList skips anything it can't match with confidence. Marking the wrong show is worse than marking none.
- Styled (ASS) subtitles are kept as they are and picked before plain ones in the same language.

### Licenses

- Serenity is MIT. Don't copy in GPL code, including from Plezy or other Jellyfin apps.

### Version 2, once it's here

- `core` knows nothing about Qt, and `core/src/api.rs` is the only door between it and the screens.
- Keep C++ to what Qt and libmpv need. Everything else is Rust or QML.
- Network, disk and mpv calls never block the thread that draws the window.
- mpv runs inside the app, so a crash in it closes Serenity. The position has to be safe on disk before that can happen.

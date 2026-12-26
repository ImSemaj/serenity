# Serenity

A clean Jellyfin desktop client that plays through mpv. Built for one person, one server, on Windows and Linux.

**Where it is:** everything planned is built. Now it gets a long test in daily use.

## Run it

Needs Node 24 and [mpv](https://mpv.io/installation/). The Windows installer brings its own mpv. On Linux, mpv comes from your system.

```
npm ci
npm run dev
```

| Command | What it does |
| --- | --- |
| `npm test` | Runs the tests, including playback against the real mpv |
| `npm run typecheck` | Checks the types |
| `npm run dist:win` | Builds the Windows installer into `dist/` |
| `npm run dist:linux` | Builds the Linux AppImage into `dist/` |

Every push to `main` builds both on GitHub, opens each one to check it starts, and keeps them for a few days.

## Put out a new version

1. Raise `version` in `package.json` and push it to `main`.
2. Publish a release on GitHub with a new tag that matches, such as `v1.3.0`.

GitHub then builds both apps and attaches them. Serenity only offers a version once its files are attached.

While this repo is private, Serenity needs a GitHub key that can only read it to get updates. Settings > App has the link to make one. Once the repo is public, updates work without a key.

## Where things are

| Folder | Holds |
| --- | --- |
| `src/main` | Everything that touches Jellyfin, mpv or the sign-in |
| `src/main/playback.ts` | Keeps mpv and Jellyfin in step |
| `src/main/outbox.ts` | Keeps your place safe while the server is down |
| `src/main/anilist.ts` | Updates AniList when you finish something |
| `src/main/anime-ids.ts` | Works out which AniList entry an episode belongs to |
| `src/main/updates.ts` | Finds, downloads and installs new versions |
| `src/main/discord.ts` | Shows what's playing on Discord |
| `src/main/art.ts` | Loads pictures without telling the page the server address |
| `resources/serenity.lua` | Draws the Skip intro and Next episode buttons inside mpv |
| `src/preload` | The only door between the page and `src/main` |
| `src/renderer` | The screens |
| `src/shared/defaults.ts` | Which libraries start with a home row, and their languages |
| `src/shared/tracks.ts` | Decides which audio and subtitles play |
| `src/shared/settings.ts` | Every setting, its default and how saved ones are read back |
| `build` | The app icon. `icon.svg` is the drawing, and `icon-small.svg` the simpler one for 40 pixels and under |
| `build/get-mpv.mjs` | Downloads the mpv that goes in the Windows installer. Its version is set here |
| `.github/smoke.mjs` | Opens a built app to check it was packed right |
| `.github/attach.sh` | Adds the built apps to a release |
| `test` | Tests, a stand-in Jellyfin server and a short sample video |

The Windows installer includes mpv, a separate program under the GNU GPL. Its license and a link to its source are in the `mpv` folder next to the app.

The sign-in token, AniList token and GitHub key are encrypted by Windows, or on Linux by KWallet or GNOME Keyring. A Linux desktop with neither gives them hardly any protection on disk. The Jellyfin token never reaches the page, the command line or a web address. The password is never saved. It's only sent without encryption to a home network, or to an address typed with `http://` that doesn't offer `https`. Server addresses and tokens don't belong in this repo.

Season matching uses [Fribb's anime-lists](https://github.com/Fribb/anime-lists), which Serenity downloads once a week.

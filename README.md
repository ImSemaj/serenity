# Serenity

A clean Jellyfin desktop client that plays through mpv. Built for one person, one server and Windows first.

**Where it is:** version 1, plus playing the next episode, skipping intros and AniList sync. Next up: updates from inside the app, and a Linux build.

## Run it

Needs Node 24 and [mpv](https://mpv.io/installation/).

```
npm ci
npm run dev
```

| Command | What it does |
| --- | --- |
| `npm test` | Runs the tests, including playback against the real mpv |
| `npm run typecheck` | Checks the types |
| `npm run dist:win` | Builds the Windows installer into `dist/` |

Every push to `main` builds an installer on GitHub and keeps it for three days. Publishing a release on GitHub with a new tag such as `v1.0.0` builds the installer and attaches it there, where it stays.

## Where things are

| Folder | Holds |
| --- | --- |
| `src/main` | Everything that touches Jellyfin, mpv or the sign-in |
| `src/main/playback.ts` | Keeps mpv and Jellyfin in step |
| `src/main/outbox.ts` | Keeps your place safe while the server is down |
| `src/main/anilist.ts` | Updates AniList when you finish something |
| `src/main/anime-ids.ts` | Works out which AniList entry an episode belongs to |
| `src/main/discord.ts` | Shows what's playing on Discord |
| `src/main/art.ts` | Loads pictures without telling the page the server address |
| `resources/serenity.lua` | Draws the Skip intro and Next episode buttons inside mpv |
| `src/preload` | The only door between the page and `src/main` |
| `src/renderer` | The screens |
| `src/shared/defaults.ts` | Which libraries start with a home row, and their languages |
| `src/shared/tracks.ts` | Decides which audio and subtitles play |
| `src/shared/settings.ts` | Every setting, its default and how saved ones are read back |
| `test` | Tests, a stand-in Jellyfin server and a short sample video |

The sign-in token is encrypted by Windows and never reaches the page, the command line or a web address. The password is never saved. Server addresses and tokens don't belong in this repo.

Season matching uses [Fribb's anime-lists](https://github.com/Fribb/anime-lists), which Serenity downloads once a week.

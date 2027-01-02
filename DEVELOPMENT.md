# Working on Serenity

Rust runs everything, Qt Quick draws the screens, and libmpv draws the video in the same window.

On CachyOS:

```
sudo pacman -S --needed rust qt6-base qt6-declarative qt6-wayland mpv
cargo build --release
./target/release/serenity
```

On Windows, install [Rust](https://rustup.rs), [Python](https://www.python.org), Visual Studio's C++ build tools and [7-Zip](https://www.7-zip.org), with `7z` on your path. Then, in PowerShell:

```
.\windows\get-qt.ps1
.\windows\get-mpv.ps1
$env:QMAKE = "$pwd\target\qt\bin\qmake.exe"
$env:MPV_LIB_DIR = "$pwd\target\mpv"
$env:MPV_INCLUDE_DIR = "$pwd\target\mpv\include"
cargo build --release
.\windows\package.ps1
.\target\serenity-rust\serenity-rust.exe
```

| Command | What it does |
| --- | --- |
| `cargo test` | Runs the tests, including playback against the real mpv and a stand-in Jellyfin server |
| `cargo clippy --all-targets` | Checks the code for common mistakes |
| `./install.sh` | Adds the built app to your app menu. Run it again to update |

GitHub runs the tests and builds the app on every pull request, and checks that it starts. To try that build, open the pull request's **Checks** tab, then **Build**, and download `serenity-rust-setup.exe` for Windows or `serenity-rust.tar.gz` for Linux under **Artifacts**. They're kept for two weeks. On Linux, then run:

```
tar -xzf serenity-rust.tar.gz && ./serenity-rust/install.sh
```

## Put out a new version

Raise `version` in `Cargo.toml`, run `cargo build` so `Cargo.lock` follows, and merge that into `main`. GitHub then builds and publishes it, and every installed copy finds it within 6 hours. A merge that leaves the version alone publishes nothing.

To try something out first, use a version like `2.1.0-alpha.1`. That becomes a pre-release, and only copies that are a pre-release themselves install it.

The app is called Serenity, but its packages, folders and programs are called `serenity-rust`, from when it was made beside version 1. Installed copies look for those names when they update, so they have to stay.

## Where things are

| Place | Holds |
| --- | --- |
| `core` | Everything behind the screens. Knows nothing about Qt |
| `core/src/api.rs` | The only door between the screens and the rest |
| `core/src/playback.rs` | Keeps mpv and Jellyfin in step |
| `core/src/media.rs` | Media keys and the desktop's playback controls |
| `core/src/outbox.rs` | Keeps your place safe while the server is down |
| `core/src/vault.rs` | Keeps sign-ins in the system's password store, and nowhere else |
| `core/src/files.rs` | Saves files so a crash or a damaged one can't lose them |
| `core/src/updates.rs` | Finds, checks and installs new versions |
| `core/src/tracks.rs` | Decides which audio and subtitles play |
| `core/src/report.rs` | Playback reports, without titles, addresses or accounts |
| `core/tests/reliability.rs` | A test for each way version 1.6 could lose or misstate your place |
| `app/qml` | The screens |
| `app/cpp` | The small part that has to be C++: the window and the video surface |
| `licenses.py` | Writes the licenses of the Rust libraries that end up in the app |
| `launcher` | What the Start menu opens on Windows. Starts the newest version that's installed |
| `windows` | Gets Qt and mpv, gathers what the app needs, and makes the installer |
| `app/icon.svg` | The drawing behind the app icon. `icon-small.svg` is the simpler one for 40 pixels and under. `icon.ico` has both, for Windows |
| `app/shaders` | Rounds and crops artwork. After a change, run `qsb --glsl "100 es,120,150" --hlsl 50 --msl 12 -o app/assets/shaders/art.frag.qsb app/shaders/art.frag` |

## Troubleshooting

Only one copy opens at a time for each folder with settings. To try a build next to the one you use, give it a folder of its own with `SERENITY_DATA`.

On Windows, settings are in `%LOCALAPPDATA%\serenity-rust`, with the cache and `mpv.log` in a `cache` folder inside. To use one of the settings below, run something like this in PowerShell: `$env:SERENITY_MPV_LOG = 1; & "$env:LOCALAPPDATA\Programs\serenity-rust\serenity-rust.exe"`

- `SERENITY_TIMES=1 serenity-rust` prints how long opening takes, in milliseconds.
- `SERENITY_NO_KEYRING=1 serenity-rust` acts as if there's no password store, so nothing about a sign-in is saved.
- `SERENITY_MPV_LOG=1 serenity-rust` writes what mpv says to `~/.cache/serenity-rust/mpv.log`. Your sign-in and your server's address are left out, but it can still name what you played, so look before sharing it.
- Press I while something plays, or open Settings > App > Playback reports afterwards. The Copy button leaves out titles, addresses and accounts, so that report is safe to share.

## Keep it private

Server addresses, tokens and keys don't belong in this repo.

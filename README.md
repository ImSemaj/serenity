# Serenity

A clean Jellyfin desktop app for Linux. Video plays through mpv inside Serenity's own window, so files play as they are and styled anime subtitles look right.

This branch is version 2, a rewrite in Rust that isn't finished. [Version 1](https://github.com/ImSemaj/serenity/tree/main) is the one to install, and it also runs on Windows.

## Not here yet

- A Windows build
- The small preview of Home in Settings
- Media keys and the desktop's own playback controls
- User scripts from mpv. Shaders and other settings in `mpv.conf` are used

## Try it

Install mpv and Qt from your package manager. On CachyOS:

```
sudo pacman -S --needed qt6-base qt6-declarative qt6-wayland mpv
```

Then download `serenity-rust.tar.gz` from the newest 2.0 version in [Releases](https://github.com/ImSemaj/serenity/releases), and run this next to it:

```
tar -xzf serenity-rust.tar.gz && ./serenity-rust/install.sh
```

It's in your app menu as **Serenity (Rust)**, and installs new versions by itself, if you let it. It keeps its own settings in `~/.config/serenity-rust`, so version 1 keeps working beside it.

To build it yourself, see [DEVELOPMENT.md](DEVELOPMENT.md).

You need an account on a Jellyfin 12 server. Skipping intros needs the [Intro Skipper](https://github.com/intro-skipper/intro-skipper) plugin on the server.

## Privacy

- Your password is never saved. It's only sent without encryption on a home network, or if you type an address starting with `http://` and the server doesn't offer `https`.
- Your sign-ins are encrypted by KWallet or GNOME Keyring. Without either of those, Serenity doesn't save them and asks you to sign in each time.
- Serenity talks to your Jellyfin server and GitHub, plus AniList and Discord if you use them. There's no tracking.

## Credits

- [Jellyfin](https://jellyfin.org), the media server this is made for. Serenity isn't affiliated with the Jellyfin project.
- [mpv](https://mpv.io) plays the video
- [Qt](https://www.qt.io) draws the screens
- [Fribb's anime-lists](https://github.com/Fribb/anime-lists) matches episodes to AniList. The data is under the Open Database License.
- [AniList](https://anilist.co), for its API
- [Albert Sans](https://github.com/usted/Albert-Sans), the font, under the SIL Open Font License

## AI disclosure

Serenity was made with AI. Claude, by Anthropic, wrote the code, the tests, the icon and this page. Codex, by OpenAI, helped plan version 2 and now reviews new changes, but it hasn't reviewed all the code that was already here. I decide what goes in and try it on my own server. It has automated tests, but no professional has reviewed its security.

## License

[MIT](LICENSE). Reuse it however you like, as long as you keep the license notice. mpv is usually built under the GPL, and Qt under the LGPL, so a package that includes them has to follow those too.

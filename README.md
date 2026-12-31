# Serenity

A clean Jellyfin desktop app for Linux and Windows. Video plays through mpv inside Serenity's own window, so files play as they are and styled anime subtitles look right.

This branch is version 2, a rewrite in Rust that isn't finished. [Version 1](https://github.com/ImSemaj/serenity/tree/main) is the one to install.

## Not here yet

- User scripts from mpv. Shaders and other settings in `mpv.conf` are used

## Try it

You need an account on a Jellyfin 12 server. Skipping intros needs the [Intro Skipper](https://github.com/intro-skipper/intro-skipper) plugin on the server.

Version 2 keeps its own settings, so version 1 keeps working beside it.

### Windows

Download `serenity-rust-setup.exe` from the newest 2.0 version in [Releases](https://github.com/ImSemaj/serenity/releases) that has one, and run it. mpv is included. Windows warns that it doesn't know the publisher, because the installer isn't signed: choose **More info**, then **Run anyway**.

It's in the Start menu as **Serenity (Rust)**, and installs new versions by itself, if you let it.

### Linux

Install mpv and Qt from your package manager. On CachyOS:

```
sudo pacman -S --needed qt6-base qt6-declarative qt6-wayland mpv
```

Then download `serenity-rust.tar.gz` from the newest 2.0 version in [Releases](https://github.com/ImSemaj/serenity/releases), and run this next to it:

```
tar -xzf serenity-rust.tar.gz && ./serenity-rust/install.sh
```

It's in your app menu as **Serenity (Rust)**, and installs new versions by itself, if you let it.

To build it yourself, see [DEVELOPMENT.md](DEVELOPMENT.md).

## Privacy

- Your password is never saved. It's only sent without encryption on a home network, or if you type an address starting with `http://` and the server doesn't offer `https`.
- Your sign-ins are encrypted by KWallet, GNOME Keyring or Windows Credential Manager. Without one of those, Serenity doesn't save them and asks you to sign in each time.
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

[MIT](LICENSE). Reuse it however you like, as long as you keep the license notice. mpv is usually built under the GPL, and Qt under the LGPL, so a package that includes them has to follow those too. The downloads come with the licenses of everything inside them.

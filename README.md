# Serenity

A clean Jellyfin desktop app for Linux and Windows. Video plays through mpv inside Serenity's own window, so files play as they are and styled anime subtitles look right.

## Features

- **Home:** a media bar, Continue watching, Recently added, and a row for each library you choose
- **Can't decide?** Serenity suggests something that fits the time you have
- **Libraries:** sorting, filtering and search
- **Details pages:** seasons, cast, ratings, similar titles and the rest of a collection
- **Audio and subtitles:** languages for each library, remembered for each show if you change them. Styled (ASS) subtitles come first, and their size is adjustable
- **Episodes:** plays the next one by itself, and skips intros and recaps
- **AniList:** updates your list when you finish something
- **Discord:** shows what you're watching
- **Media keys** and the desktop's own playback controls
- **Your place is safe:** if the server drops, your position is kept and sent later
- **Looks:** dark, OLED black, or colors that match the artwork
- **mpv:** uses the shaders and other settings in your `mpv.conf`, but not user scripts
- **Updates:** installs new versions by itself, if you let it

## Install

You need an account on a Jellyfin 12 server. Skipping intros needs the [Intro Skipper](https://github.com/intro-skipper/intro-skipper) plugin on the server.

### Windows

Download `serenity-rust-setup.exe` from the [newest version](https://github.com/ImSemaj/serenity/releases/latest) and run it. mpv is included. Windows warns that it doesn't know the publisher, because the installer isn't signed: choose **More info**, then **Run anyway**.

### Linux

Install mpv and Qt from your package manager. On CachyOS:

```
sudo pacman -S --needed qt6-base qt6-declarative qt6-wayland mpv
```

Then download `serenity-rust.tar.gz` from the [newest version](https://github.com/ImSemaj/serenity/releases/latest), and run this next to it:

```
tar -xzf serenity-rust.tar.gz && ./serenity-rust/install.sh
```

Serenity is in your app menu after that.

### Coming from version 1

Version 1 doesn't update itself to version 2, so this takes a few steps:

1. Open version 1 once while it can reach your server, in case it still has a position to send.
2. Remove version 1. Both are called Serenity, so on Windows its uninstaller would take version 2 out of the Start menu.
3. Install version 2 as above, sign in, and choose your settings again. What you've watched is on your server, so that stays.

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

## Building it yourself

See [DEVELOPMENT.md](DEVELOPMENT.md).

## License

[MIT](LICENSE). Reuse it however you like, as long as you keep the license notice. mpv is usually built under the GPL, and Qt under the LGPL, so a package that includes them has to follow those too. The downloads come with the licenses of everything inside them.

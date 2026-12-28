# Serenity

A clean Jellyfin desktop app for Windows and Linux. It plays everything through mpv, so files play as they are and styled anime subtitles look right.

**Version 2 is in the works.** It's a rewrite in Rust that plays video inside Serenity's own window. It isn't finished, so version 1 is still the one to install. You can follow along on the [v2 branch](https://github.com/ImSemaj/serenity/tree/v2).

## Features

- **Home:** a media bar, Continue watching, Recently added, and a row for each library you choose
- **Libraries:** sorting, filtering and search
- **Details pages:** seasons, cast, ratings, similar titles and the rest of a collection
- **Audio and subtitles:** languages for each library, remembered for each show if you change them. Styled (ASS) subtitles come first, and their size is adjustable
- **Episodes:** plays the next one by itself, and skips intros and recaps
- **AniList:** updates your list when you finish something
- **Discord:** shows what you're watching
- **Your place is safe:** if the server drops, your position is kept and sent later
- **Looks:** dark, OLED black, or colors that match the artwork
- **Updates:** installs new versions by itself, if you let it

## Install

Download the newest version from [Releases](https://github.com/ImSemaj/serenity/releases). You need an account on a Jellyfin 12 server.

- **Windows:** run `Serenity-Setup`. It comes with mpv. Windows may warn about an unknown publisher, because the installer isn't signed.
- **Linux:** make the `AppImage` executable and open it. Install mpv from your package manager first.

Skipping intros needs the [Intro Skipper](https://github.com/intro-skipper/intro-skipper) plugin on the server.

## Privacy

- Your password is never saved. It's only sent without encryption on a home network, or if you type an address starting with `http://` and the server doesn't offer `https`.
- Your sign-ins are encrypted by Windows, or by KWallet or GNOME Keyring on Linux. Without either of those, Linux gives them hardly any protection.
- Serenity talks to your Jellyfin server and GitHub, plus AniList and Discord if you use them. There's no tracking.

## Credits

- [Jellyfin](https://jellyfin.org), the media server this is made for. Serenity isn't affiliated with the Jellyfin project.
- [mpv](https://mpv.io) plays the video. The Windows installer includes an unchanged copy, a separate program under the GNU GPL, with its license and a link to its source.
- [Fribb's anime-lists](https://github.com/Fribb/anime-lists) matches episodes to AniList. The data is under the Open Database License.
- [AniList](https://anilist.co), for its API
- [Albert Sans](https://github.com/usted/Albert-Sans), the font, under the SIL Open Font License
- [Electron](https://www.electronjs.org), [React](https://react.dev) and [electron-updater](https://www.electron.build)

The full license texts come with the app, in `licenses.txt`.

## AI disclosure

Serenity was made with AI. Claude, by Anthropic, wrote the code, the tests, the icon and this page. Codex, by OpenAI, helped plan version 2 and now reviews new changes, but it hasn't reviewed all the code that was already here. I decide what goes in and try it on my own server. It has automated tests, but no professional has reviewed its security.

## Building it yourself

See [DEVELOPMENT.md](DEVELOPMENT.md).

## License

[MIT](LICENSE). Reuse it however you like, as long as you keep the license notice. mpv and the other projects above keep their own licenses.

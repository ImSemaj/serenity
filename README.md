# Serenity

A clean Jellyfin desktop app for Linux. Video plays through mpv inside Serenity's own window, so files play as they are and styled anime subtitles look right.

This branch is version 2, a rewrite in Rust that isn't finished. [Version 1](https://github.com/ImSemaj/serenity/tree/main) is the one to install, and it also runs on Windows.

## Not here yet

- Updates from inside the app
- A Windows build
- The small preview of Home in Settings
- Media keys and the desktop's own playback controls
- User scripts from mpv. Shaders and other settings in `mpv.conf` are used

## Try it

[DEVELOPMENT.md](DEVELOPMENT.md) has how to build it. `./install.sh` then adds it to your app menu as **Serenity (Rust)**. It keeps its own settings in `~/.config/serenity-rust`, so version 1 keeps working beside it.

You need an account on a Jellyfin 12 server. Skipping intros needs the [Intro Skipper](https://github.com/intro-skipper/intro-skipper) plugin on the server.

## Privacy

- Your password is never saved. It's only sent without encryption on a home network, or if you type an address starting with `http://` and the server doesn't offer `https`.
- Your sign-ins are kept in KWallet or GNOME Keyring. Without either of those, they go in a file that only your account can read, and Serenity tells you so.
- Serenity talks to your Jellyfin server, plus AniList, GitHub and Discord if you use AniList or Discord. There's no tracking.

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

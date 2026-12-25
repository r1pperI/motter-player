<div align="center">

<img src="emblem/motter.png" width="128" alt="">

<h1>Motter Player</h1>

<p>A light desktop player for Spotify. Black, orange, nothing extra.</p>

<p><a href="https://github.com/r1pperI/motter-player/releases/latest"><b>Download for Windows and Mac</b></a></p>

<p><a href="https://github.com/r1pperI/motter-player/actions/workflows/build.yml"><img src="https://github.com/r1pperI/motter-player/actions/workflows/build.yml/badge.svg?branch=main" alt="Build"></a></p>

<p><a href="README.md">Українська</a> · <a href="README.ru.md">Русский</a></p>

</div>

![The home page](docs/pictures/home.png)

| | |
|---|---|
| ![](docs/pictures/search.png) | ![](docs/pictures/playlist.png) |
| ![](docs/pictures/lyrics.png) | ![](docs/pictures/library.png) |

The songs and names in the pictures are made up.

**This is not an official Spotify program.** It is not connected with Spotify AB or approved by it. It uses internal Spotify addresses, which the company may change or close. Use it at your own risk.

## What it does

- Search with suggestions: artists, songs, albums and other people's playlists. Finds artists in Cyrillic letters too.
- Playlists, folders, Liked Songs, albums, podcasts. You can create and edit playlists.
- Lyrics that follow the music.
- Queue, radio, sleep timer, repeating a part of a song.
- Your own files: MP3, M4A, AAC, FLAC, Ogg and WAV.
- Mini player, tray icon and media keys (Windows).
- Six languages: Ukrainian, English, Russian, Polish, German, Spanish.
- Written in Rust: opens at once and hardly loads the computer.

## What you need

- Windows 10 or 11 (64 bit), or a Mac with an Apple processor.
- Spotify Premium.
- Spotify Soloist, a small program by Spotify that plays the music. Motter Player gets it from Spotify and checks its signature. You create the key on Spotify's page.

Without Premium you can only play your own files.

## First steps

1. Open the program and choose a language.
2. Sign in: the program shows a code and you confirm it on Spotify's page. You never type your password into the program.
3. Follow the three steps on the home page: install Soloist, paste the key, choose Motter Player in the Spotify app on your phone.

The program has no paid signature, so the system warns before the first start:

- **The browser** may say that the file is not commonly downloaded. In Edge point at the file, press "…", then "Keep".
- **Windows:** press "More info", then "Run anyway".
- **Mac:** open System Settings → Privacy & Security and press "Open Anyway". The Mac version is built and tested automatically, but nobody has tried it by hand yet.

## Keys

| Keys | What they do |
|---|---|
| Space | play or pause |
| Ctrl + ← / → | previous or next song |
| Shift + ← / → | 5 seconds back or forward |
| Ctrl + ↑ / ↓, M | volume, mute |
| Ctrl + S, Ctrl + R | shuffle, repeat |
| L, Q | lyrics, queue |
| Ctrl + F or Ctrl + K | search |
| Ctrl + Shift + M, F11 | mini player, full screen |

On a Mac press Command instead of Ctrl.

## Your data

Your sign-in and the Soloist key are stored encrypted on your computer. The program collects no statistics. It looks for lyrics at Spotify and at lrclib.net, which only gets the title, artist, album and length. When it starts, it asks GitHub whether there is a new version. More in the [privacy policy](PRIVACY.md).

## Building

You need Rust 1.100.1.

    cargo test --workspace
    cargo build --release -p motter-app

How to take part is in [CONTRIBUTING.md](CONTRIBUTING.md).

## Code signing policy

The files are not signed yet. How they will be signed, and by whom, is in the [code signing policy](CODE_SIGNING.md).

## License

The code is open under the [MIT license](LICENSE): you may use and change it if you keep the author's name. The [emblem and the name](emblem/README.md) are not part of it. The licenses of the libraries are in [THIRD_PARTY_LICENSES.txt](THIRD_PARTY_LICENSES.txt). Spotify is a trademark of Spotify AB.

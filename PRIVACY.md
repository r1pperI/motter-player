# Privacy policy

Motter Player has no servers of its own. It collects no statistics, shows no advertising and sends nothing to its author.

## What stays on your computer

- Your sign-in at Spotify and the Soloist key. Both are encrypted: on Windows for your Windows account, on a Mac with a key in your login keychain. The program never sees your Spotify password.
- Settings, the last queue, the last home page and library, and covers.

On Windows this is in `%LOCALAPPDATA%\motter-player`, on a Mac in `~/Library/Application Support/motter-player`. Removing the program leaves this folder. You can delete it by hand.

## Who the program talks to

| Whom | When | What they get |
|---|---|---|
| Spotify | when you sign in, browse, search, play music and change playlists | what is needed for it, under your own Spotify account. [Spotify's privacy policy](https://www.spotify.com/privacy) applies |
| Spotify's download server | when you ask the program to install Soloist, or when the installed Soloist is about to expire | a request for the file |
| [lrclib.net](https://lrclib.net) | when lyrics, the large player or the mini player is open | title, artist, album and length of the song, also of your own files. No account, no name |
| GitHub | shortly after the start, and when you press the update button | a request for the newest version. [GitHub's privacy statement](https://docs.github.com/site-policy/privacy-policies/github-general-privacy-statement) applies |

As with every connection on the internet, each of them sees your internet address.

Lyrics from lrclib.net and the question for a new version cannot be switched off in version 0.1.0. A lyrics file (`.lrc`) beside a song of your own is used without asking anyone.

## Questions

Write them under [Issues](https://github.com/r1pperI/motter-player/issues). Please leave out anything private: everyone can read it.

# Taking part

Reports, ideas and changes are welcome in Ukrainian, English or Russian.

- For a bug use the form under **Issues** and add the text from Settings → About → Copy debug info.
- For a larger change please open an issue first, so that nobody works in vain.

## The project

| Folder | What is in it |
|---|---|
| `crates/core` | Spotify's answers, sign-in, queries, lyrics, covers |
| `crates/player` | the queue, Soloist, your own files |
| `crates/ui` | window, drawing, text, input |
| `app` | the pages, menus, settings and texts |

## Before a pull request

    cargo test --workspace

- Every text of the program exists in all six languages; a test checks it.
- New answers of Spotify get a test with a made-up example. No real account data in tests.
- Music is played only by Spotify Soloist. Changes that download or decrypt Spotify's audio or go around Premium are not accepted.

To see every screen without an account, as pictures in `shots/`:

    cargo run -p motter-app --features pictures -- --pictures

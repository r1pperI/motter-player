# Code signing policy

**State:** the published files are not signed yet. We want to sign the Windows files through SignPath Foundation, which does this free of charge for open source projects. This page says how it will work. Until then compare a download with `SHA256SUMS.txt` on the page of the release.

Once the project is accepted: Free code signing provided by [SignPath.io](https://about.signpath.io/), certificate by [SignPath Foundation](https://signpath.org/). Windows then shows SignPath Foundation as the publisher.

## What is signed

- Only the program and the Setup for Windows that [the workflow of this project](.github/workflows/build.yml) builds on GitHub's own computers from the source code here.
- Only published versions, never builds of single changes.
- Never files of others. Spotify Soloist is not part of the packages: the program gets it from Spotify when the user asks for it.

## Who does what

| Role | Who |
|---|---|
| Author | [r1pperI](https://github.com/r1pperI) |
| Reviewer of changes by others | [r1pperI](https://github.com/r1pperI) |
| Approver of every signature | [r1pperI](https://github.com/r1pperI) |

Every signature is approved by hand.

## Privacy

What the program sends, and to whom, is in the [privacy policy](PRIVACY.md).

## Something is wrong with a signed file?

Please tell us as described in [SECURITY.md](SECURITY.md).

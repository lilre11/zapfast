# Private build

This is ZapFast with three changes, so the copy you run is the copy you checked:

1. **The WhatsApp session is encrypted.** `session.db` holds the keys that make
   this computer a linked device. Upstream saves it unencrypted; here it is a
   SQLCipher database under the same Windows Credential Manager key that already
   protects the message archive. An existing unencrypted session is encrypted in
   place on first start. If the key is ever lost, the unreadable session is
   renamed `session.db.unreadable-<time>` and ZapFast shows a QR code to link
   again: nothing is deleted.
2. **No self-updater.** The app never asks GitHub for new releases and cannot
   download or install one. The "Check for updates" settings are hidden. To
   update, merge a newer reviewed upstream version and build again.
3. **Link previews are off by default.** Previewing a link means opening that
   page from your computer, which tells the site your IP address. Turn it on
   under Settings > Link previews. The phone's own "Disable link previews"
   setting still applies too.

Unchanged, and worth knowing:

- Messages still travel through WhatsApp's servers, end-to-end encrypted, as
  with the official app.
- ZapFast is not an official WhatsApp client. WhatsApp may restrict accounts
  that use unofficial clients.
- GIF search only contacts GIPHY if you enter your own GIPHY key. Signal sticker
  packs are downloaded only when you import one.

## Building

The `Private Windows build` workflow (`.github/workflows/private-windows-build.yml`)
builds `zapfast.exe` on GitHub's Windows machines, runs the tests for these
changes, and uploads a zip with the program, its SHA-256 checksum, and the
commit it was built from. It runs on every push to `main`, or by hand from the
Actions tab. The zip is under the run's Artifacts and is deleted after 30 days.

## Versions and releases

Private releases are numbered on their own: `v1`, `v2`, and so on. They do not
follow the upstream version in `Cargo.toml`, which the app reports in About.

| Release | Upstream base | Built from |
|---------|---------------|------------|
| `v1` | 0.22.1 (`1926cd8`) | `c3f8ffe` |

To make a release, download the zip from the build of the commit you want,
then create a GitHub release with a new `v<n>` tag on that commit and attach
the zip. Releases keep their files; artifacts do not. Add a row above.

This fork is public, so its releases can be downloaded by anyone.

Two upstream workflows are disabled in this fork's Actions settings, because
they cannot work here:

- `Docs` publishes zapfast.rocks and needs GitHub Pages.
- `Release` builds upstream's signed packages and requires the tag to match
  the `Cargo.toml` version.

## Updating from upstream

```
git remote add upstream https://github.com/crmne/zapfast.git
git fetch upstream
git log --oneline main..upstream/main   # review what changed
git merge upstream/main
git push
```

The push runs the build again. If the merge changes the `Cargo.toml` version,
note the new upstream base in the table when you release.

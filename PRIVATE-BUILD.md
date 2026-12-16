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
changes, and attaches a zip with the program, its SHA-256 checksum, and the
commit it was built from.

## Updating from upstream

```
git remote add upstream https://github.com/crmne/zapfast.git
git fetch upstream
git log --oneline private-build..upstream/main   # review what changed
git merge upstream/main
git push
```

The push runs the build again.

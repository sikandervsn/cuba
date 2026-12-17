# Automatic updates

Copies installed with `Cuba-Setup-x64.exe` update themselves (`studio/src/update.rs`). The Microsoft
Store updates its own copy, and a copy run from anywhere else is never touched.

1. At most once a day, in the background, Cuba asks
   `https://api.github.com/repos/sikandervsn/cuba/releases/latest` for the newest release.
2. If its tag (`v1.2.2`) is newer than the running version, Cuba downloads the release assets
   `Cuba-Setup-x64.exe` and `Cuba-Setup-x64.exe.sig` with Windows' own `curl.exe` (HTTPS only).
3. It keeps them only if the ed25519 signature matches the public key built into Cuba.
4. The status bar says the update is ready. When Cuba closes, the installer runs with
   `--silent --update`, waits for Cuba to exit and installs over it in the same folder.
5. The next start shows "Updated to Cuba x.y.z" once.

Users turn it off in File › Updates (or by creating `%LOCALAPPDATA%\Cuba\no-auto-update`).

## Releasing a new version

1. Raise `version` in `studio/Cargo.toml`, build the release exe and the installer.
2. Sign the installer: `node scripts/sign-update.js path\to\Cuba-Setup-x64.exe`
   (writes `Cuba-Setup-x64.exe.sig`).
3. Attach **both** files to the GitHub release, with the tag `v<version>`, and mark it Latest.
   A release without the `.sig` is ignored by every installed Cuba.

## The signing key

The private key is `%USERPROFILE%\.cuba-keys\update-ed25519.pem` (or `CUBA_SIGNING_KEY`). It is not
in the repository. **Keep a backup somewhere safe**: without it, no installed Cuba can be updated
automatically any more, and anyone who gets it could sign an update. If it is lost or leaked, put a
new public key in `update.rs` and ship that version by hand (users reinstall once).

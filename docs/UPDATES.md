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

## Linux

- **Installed with `install.sh`** (the `.tar.gz`): the same steps, with `Cuba-Linux-x64.tar.gz` and its `.sig`,
  fetched with the system's `curl` or `wget`. When Cuba closes, it unpacks the program, checks that it starts and is
  the version announced, and puts it in place of the old one in one step; if anything is wrong the old one stays.
  `install.sh` leaves the program's path in `~/.local/share/cuba/installed`: only that copy updates itself.
- **Installed from the `.deb`**: the system owns the files, so once a day Cuba only says that a newer version is out.
- Users turn it off in File › Updates (or by creating `~/.local/share/cuba/no-auto-update`).
- The first Linux release (1.2.4) has no updater: those copies have to be installed again once.

## Releasing a new version

1. Raise `version` in `studio/Cargo.toml`, build the release exe and the installer.
2. Sign the installer: `node scripts/sign-update.js path\to\Cuba-Setup-x64.exe`
   (writes `Cuba-Setup-x64.exe.sig`).
   Do the same for `Cuba-Linux-x64.tar.gz` (from `studio/packaging/linux/pack.js`).
3. Attach the installer, the `.tar.gz`, their `.sig` files and the `.deb` to the GitHub release, with the tag `v<version>`, and mark it Latest.
   A release without a `.sig` is ignored by the installed copies it was for.

## The signing key

The private key is `%USERPROFILE%\.cuba-keys\update-ed25519.pem` (or `CUBA_SIGNING_KEY`). It is not
in the repository. **Keep a backup somewhere safe**: without it, no installed Cuba can be updated
automatically any more, and anyone who gets it could sign an update. If it is lost or leaked, put a
new public key in `update.rs` and ship that version by hand (users reinstall once).

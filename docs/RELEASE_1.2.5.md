Cuba 1.2.5 brings automatic updates to Linux.

**Linux**
- Copies installed from the `.tar.gz` update themselves: Cuba downloads the new version in the background and installs it when you close it. Copies from the `.deb` tell you when a new version is out.
- The first Linux version (1.2.4) cannot update itself. If you have it, install this one by hand once.

**Fixes**
- The measured length stays inside the view when you measure near its edge.
- Agents connected to Cuba on Linux stay inside their folder even when another folder's name differs only in capital letters.

Designs from 1.2.4 open unchanged.

**Download**
- Windows 10 and 11: `Cuba-Setup-x64.exe` (28 MB, per-user, no admin rights). Copies installed with an earlier installer (1.2.1 or later) update themselves.
- Ubuntu, Debian, Mint: `Cuba-Linux-x64.deb` (26 MB), then `sudo apt install ./Cuba-Linux-x64.deb`.
- Any other Linux (64-bit Intel or AMD, glibc 2.31 or later): `Cuba-Linux-x64.tar.gz` (26 MB), unpack it and run `./install.sh` (no root). Tested on Ubuntu 26.04.

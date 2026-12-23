Cuba 1.2.6 is a round of fixes from long testing on a real Ubuntu laptop. Most of them help on Windows too.

**Linux**
- Cuba no longer freezes while a file window is open, and file windows open next to the design. When the desktop's own file window does not work, Cuba opens another kind.
- On Wayland desktops (Ubuntu's default) the window has a title bar with the name of the design, and files can be dropped onto it.
- Labels use the system's own font and fit. On small screens Cuba opens maximised, so the bottom bar is not cut off.
- The window stays quick while a big design builds.
- Ctrl+Shift+drag also draws a lasso, as many desktops keep Alt+drag for windows.

**Fixes**
- Copy and paste to and from other programs works. It did nothing before, on Windows too.
- A full disk or a crash in the middle of a save no longer loses the design: the old file stays until the new one is complete.
- A design with many parts builds in about half the memory.
- Constrain and Trim open the sketch you just drew, not an empty one.
- Fillet and chamfer no longer pick an edge hidden behind the part, and do pick one that is covered only in the middle.
- An inserted design lands beside the parts already there, not inside them.
- Ctrl+Z in a new number no longer brings back an old one, and undoes the constraint just added.
- STEP and IGES files with accented names from older programs open. After an import, the list shows the part being edited.
- A damaged or empty design says so when you open it, and a step that leaves nothing of the part says so.
- A build that follows another at once shows its progress.
- Esc closes the shortcut sheet, and keys no longer change the model behind it.
- Agents: a line that is not JSON gets an answer instead of silence, and a link cannot lead out of the agent's folder.

Designs from 1.2.5 open unchanged.

**Download**
- Windows 10 and 11: `Cuba-Setup-x64.exe` (28 MB, per-user, no admin rights). Copies installed with an earlier installer (1.2.1 or later) update themselves.
- Ubuntu, Debian, Mint: `Cuba-Linux-x64.deb` (26 MB), then `sudo apt install ./Cuba-Linux-x64.deb`.
- Any other Linux (64-bit Intel or AMD, glibc 2.31 or later): `Cuba-Linux-x64.tar.gz` (26 MB), unpack it and run `./install.sh` (no root). Copies installed this way with 1.2.5 update themselves. Tested on Ubuntu 26.04.

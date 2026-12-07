# Security

## Reporting a vulnerability
Please report security problems privately through GitHub: **Security → Report a vulnerability** on this repository
(do not open a public issue). You will get a reply within a few days.

## What Cuba does to stay safe
- **No network access.** Cuba, the simulator and the MCP server never connect to the internet.
- **Scripts opened in the window cannot write files**: `save` and `export_*` commands are skipped when a `.json` script is opened from the GUI.
- **Untrusted files** (STL, 3MF, STEP, IGES, `.cuba`) are parsed with bounds checks and size limits; a broken file gives an error, not a crash.
- **DLL-planting protection**: `cuba.exe` and the installer only load system DLLs from System32 (`/DEPENDENTLOADFLAG` + `SetDefaultDllDirectories`), so a malicious DLL in Downloads is ignored.
- **Per-user install, no administrator rights.** The uninstaller removes only the files and registry keys it created, and never deletes a folder that still holds your files.
- **Dependencies** are checked against the OSV / RustSec advisory database before each release.

## Known limits
- The Windows installer is not code-signed yet, so SmartScreen shows "Windows protected your PC" on first run (choose *More info → Run anyway*).
- The MCP server only reads and writes files inside the folder it starts in (choose it with `--root <folder>`). If you start it with `--any-path`, an AI agent connected to it can read and write files wherever your user can.

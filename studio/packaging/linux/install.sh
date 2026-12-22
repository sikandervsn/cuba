#!/bin/sh
# Installs Cuba for this user only (no root): ./install.sh        Removes it: ./install.sh --remove
set -e
here=$(cd "$(dirname "$0")" && pwd)
bin="$HOME/.local/bin"
share="${XDG_DATA_HOME:-$HOME/.local/share}"
refresh() {
  command -v update-mime-database >/dev/null 2>&1 && update-mime-database "$share/mime" >/dev/null 2>&1 || true
  command -v update-desktop-database >/dev/null 2>&1 && update-desktop-database "$share/applications" >/dev/null 2>&1 || true
}
if [ "$1" = "--remove" ]; then
  rm -f "$bin/cuba" "$share/applications/cuba.desktop" "$share/icons/hicolor/scalable/apps/cuba.svg" "$share/mime/packages/cuba.xml" "$share/cuba/installed"
  rm -rf "$share/cuba/update"
  refresh
  echo "Cuba is removed. Its autosave and settings are still in $share/cuba"
  exit 0
fi
mkdir -p "$bin" "$share/cuba" "$share/applications" "$share/icons/hicolor/scalable/apps" "$share/mime/packages"
# Replaced in one step, so it also works while Cuba is open.
cp "$here/cuba" "$bin/cuba.new" && chmod 755 "$bin/cuba.new" && mv -f "$bin/cuba.new" "$bin/cuba"
# The menu may not have ~/.local/bin on its PATH: give it the full path.
sed "s|^Exec=cuba|Exec=\"$bin/cuba\"|" "$here/cuba.desktop" > "$share/applications/cuba.desktop"
cp "$here/cuba.svg" "$share/icons/hicolor/scalable/apps/cuba.svg"
cp "$here/cuba.xml" "$share/mime/packages/cuba.xml"
# Which copy may update itself (File > Updates in Cuba).
printf '%s\n' "$bin/cuba" > "$share/cuba/installed"
refresh
echo "Cuba is installed: open it from the applications menu, or run: cuba"
case ":$PATH:" in *":$bin:"*) ;; *) echo "($bin is not on your PATH yet: log in again, or run $bin/cuba)";; esac

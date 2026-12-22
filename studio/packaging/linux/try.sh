#!/usr/bin/env bash
# Tries the Linux packages on a spare or virtual Ubuntu (it installs and removes things with sudo, so
# not on a computer in daily use):  bash try.sh <folder with the packages> <folder for pictures>
set -eu
out=$1; shots=$2; mkdir -p "$shots"; cd "$(dirname "$0")/../../.."
ok() { echo "OK    $*"; }
bad() { echo "FAILED $*"; exit 1; }
sudo apt-get update -qq
sudo apt-get install -y -qq "$out/Cuba-Linux-x64.deb" xvfb openbox xdotool imagemagick libgl1-mesa-dri desktop-file-utils xdg-utils > /tmp/apt.log 2>&1 || { tail -30 /tmp/apt.log; bad "the .deb does not install"; }
[ "$(command -v cuba)" = /usr/bin/cuba ] && cuba --version | grep -q '^cuba [0-9]' && ok ".deb installs: $(cuba --version | head -1)"
desktop-file-validate /usr/share/applications/cuba.desktop && ok "menu entry is valid"
[ "$(xdg-mime query filetype studio/examples/bracket.cuba)" = application/x-cuba ] && ok ".cuba files are known" || bad ".cuba files are not known"

node tests/volumes.js /usr/bin/cuba tests/volumes.tsv && ok "designs come out as on Windows"

# The server for AI agents: works in its folder, refuses to leave it.
mkdir -p /tmp/Agent /tmp/agent && cd /tmp/Agent
call() { printf '{"jsonrpc":"2.0","id":%s,"method":"tools/call","params":{"name":"cuba","arguments":{"commands":%s}}}\n' "$1" "$2"; }
{ echo '{"jsonrpc":"2.0","id":0,"method":"initialize","params":{}}'
  call 1 '[{"cmd":"add","feature":{"type":"Box","corner":[0,0,0],"size":[10,20,30]}},{"cmd":"save","path":"box.cuba"},{"cmd":"export_step","path":"box.step"},{"cmd":"render","path":"box.png"}]'
  call 2 '[{"cmd":"save","path":"/tmp/agent/other.cuba"}]'
  call 3 '[{"cmd":"save","path":"../out.cuba"}]'; } | cuba mcp > /tmp/mcp.log
[ -s box.cuba ] && [ -s box.step ] && [ -s box.png ] && ok "agent server saves, exports and renders" || { cat /tmp/mcp.log; bad "agent server"; }
[ "$(grep -c 'refused:' /tmp/mcp.log)" = 2 ] && [ ! -e /tmp/agent/other.cuba ] && [ ! -e /tmp/out.cuba ] && ok "agent server stays in its folder" || { cat /tmp/mcp.log; bad "agent server left its folder"; }
cp box.png "$shots/agent-render.png"; cd - > /dev/null

# The window, on a virtual screen with Mesa's software OpenGL.
export DISPLAY=:77 XDG_DATA_HOME=/tmp/cuba-data LIBGL_ALWAYS_SOFTWARE=1; unset WAYLAND_DISPLAY || true
Xvfb :77 -screen 0 1280x800x24 +extension GLX > /tmp/xvfb.log 2>&1 & sleep 2; openbox > /dev/null 2>&1 & sleep 1
shot() { import -window root "$shots/$1.png"; }
open() { cuba "$@" > /tmp/window.log 2>&1 & app=$!; for _ in $(seq 60); do w=$(xdotool search --onlyvisible --class cuba 2>/dev/null | tail -1) && [ -n "$w" ] && break; kill -0 $app 2>/dev/null || break; sleep 0.5; done; sleep 4
  kill -0 $app 2>/dev/null && [ -n "${w:-}" ] || { cat /tmp/window.log; bad "the window does not open"; }; }
open; shot 1-start
# Draw a rectangle with the mouse, then extrude it from the keyboard.
xdotool key r; sleep 1; xdotool mousemove 560 340 click 1; sleep 1; xdotool mousemove 760 460; sleep 1; xdotool click 1; sleep 2; shot 2-rectangle
xdotool key Return; sleep 1; xdotool key e; sleep 2; shot 3-extrude; xdotool key Return; sleep 3; shot 4-solid
kill -0 $app && ok "drawing does not stop Cuba"
sleep 60; ls /tmp/cuba-data/cuba/*.cuba > /dev/null 2>&1 && ok "autosave is kept in the Linux data folder" || { find /tmp/cuba-data; bad "no autosave"; }
kill $app; wait $app 2>/dev/null || true; rm -rf /tmp/cuba-data
open studio/examples/bracket.cuba; shot 5-bracket; kill $app; wait $app 2>/dev/null || true; rm -rf /tmp/cuba-data
cuba play studio/examples/robot_arm.json > /tmp/window.log 2>&1 & app=$!; sleep 25; shot 6-robot-arm; kill -0 $app && ok "robot arm builds in the window" || { cat /tmp/window.log; bad "robot arm"; }
kill $app; wait $app 2>/dev/null || true
unset XDG_DATA_HOME

# The .tar.gz: installs for one user, runs, and removes itself.
sudo apt-get remove -y -qq cuba-cad > /dev/null; [ ! -e /usr/bin/cuba ] && ok ".deb removes itself"
mkdir -p /tmp/tar && tar -xzf "$out/Cuba-Linux-x64.tar.gz" -C /tmp/tar && sh /tmp/tar/cuba-*/install.sh
"$HOME/.local/bin/cuba" --version > /dev/null && desktop-file-validate "$HOME/.local/share/applications/cuba.desktop" && ok ".tar.gz installs"
sh /tmp/tar/cuba-*/install.sh --remove && [ ! -e "$HOME/.local/bin/cuba" ] && ok ".tar.gz removes itself"
echo "Everything passed."

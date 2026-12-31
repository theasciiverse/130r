#!/bin/sh
# Records the 100x30 catalog preview, asciiverse/130r.cast (hub/RECORDING.md):
# the game's test driver on the first corners of Monaco in the block view, first from
# behind the car, then on board. asciinema records a tmux pane (own socket, no
# status line, no user config). Needs asciinema 3, tmux and a graphics card.
#   asciiverse/record-preview.sh target/release/130r [out.cast]
set -eu
binary=$(cd "$(dirname "$1")" && pwd)/$(basename "$1")
here=$(cd "$(dirname "$0")" && pwd)
out=${2:-$here/130r.cast}
home=$(mktemp -d)
sock=avrec$$
trap 'tmux -L $sock kill-server 2>/dev/null; rm -rf "$home"' EXIT
mkdir "$home/bin" && cp "$binary" "$home/bin/130r"
cd "$home"  # nothing in the recording names a local path
export HOME="$home" XDG_STATE_HOME="$home/state" PATH="$home/bin:$PATH" \
  USER=player LOGNAME=player TERM=xterm-256color COLORTERM=truecolor LANG=C.UTF-8 \
  R130_NO_AUDIO=1 R130_SKIP_SPLASH=1 R130_AUTOSTART=1 R130_CIRCUIT=monaco \
  R130_BOT=1 R130_CELLS=1 R130_CELLS_FPS=24
tmux -L "$sock" -f /dev/null new-session -d -s rec -x 100 -y 30 130r \
  \; set -g status off \; set -g escape-time 0 \; set -ga terminal-overrides ",*:Tc"
(sleep 13
 tmux -L "$sock" send-keys -t rec c
 sleep 10.5
 tmux -L "$sock" kill-server) &
drive=$!
asciinema rec --headless --overwrite -q --window-size 100x30 --idle-time-limit 2 \
  --capture-env "TERM,COLORTERM,LANG" --title "130R" \
  --command "tmux -L $sock attach -t rec" "$home/raw.cast" || true
wait "$drive" || true
python3 -I "$here/castthin.py" "$home/raw.cast" "$out"

#!/bin/bash
# Opens and closes the real window (not the demo) and shows whether the background program
# took over. It should for a live pattern, and must not for a built-in effect.
#
#   tools/handover.sh Comet     ->  background program: running
#   tools/handover.sh static    ->  background program: none
if [ -z "$HANDOVER_INSIDE" ]; then
    HANDOVER_INSIDE=1 exec xvfb-run -a -s "-screen 0 800x820x24" "$0" "$@"
fi
source "$(dirname "$0")/common.sh"
export XDG_DATA_HOME=$(mktemp -d); mkdir -p "$XDG_DATA_HOME/led4asus"; state "$1" > "$XDG_DATA_HOME/led4asus/app.ron"
"$ROOT/target/debug/Led4Asus" 2>/dev/null & APP=$!; sleep 4
python3 -I "$ROOT/tools/close.py" "$(xdotool search --name '^Led4Asus$' | head -1)"; sleep 2
kill -0 $APP 2>/dev/null && echo "window: STILL OPEN" || echo "window: closed"
found=none
for pid in $(pgrep -f 'debug/Led4Asus-live'); do
    grep -qz "XDG_DATA_HOME=$XDG_DATA_HOME$" "/proc/$pid/environ" && { found=running; kill "$pid"; }
done
echo "background program: $found"; rm -rf "$XDG_DATA_HOME"

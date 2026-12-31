#!/bin/bash
# Measures the processor time of the window's own thread for 15 seconds, as a share of one
# core. Drawing done by the graphics card isn't counted, because it is simulated here.
#
#   tools/cost.sh STATE [SCROLL_NOTCHES] [focus]
#
# Without "focus" the window has no keyboard focus, as when you use another program.
if [ -z "$COST_INSIDE" ]; then
    COST_INSIDE=1 exec xvfb-run -a -s "-screen 0 480x780x24" "$0" "$@"
fi
source "$(dirname "$0")/common.sh"
DATA=$(mktemp -d); mkdir -p "$DATA/led4asusdemo"; state "$1" > "$DATA/led4asusdemo/app.ron"
XDG_DATA_HOME=$DATA LP_NUM_THREADS=1 "$ROOT/target/release/Led4Asus" --demo 2>/dev/null & APP=$!; sleep 4
if [ "${2:-0}" -gt 0 ]; then
    xdotool mousemove 240 600; for i in $(seq "$2"); do xdotool click 5; sleep .1; done; sleep 2
fi
[ "$3" = focus ] && { xdotool windowfocus "$(xdotool search --name '^Led4Asus demo$' | head -1)"; sleep 2; }
used() { awk '{print $1}' /proc/$APP/task/$APP/schedstat; }
a=$(used); sleep 15; b=$(used)
awk -v a="$a" -v b="$b" -v n="$*" 'BEGIN {printf "%-24s %5.0f ms in 15 s = %.2f%% of one core\n", n, (b-a)/1e6, (b-a)/1.5e8}'
kill $APP; rm -rf "$DATA"

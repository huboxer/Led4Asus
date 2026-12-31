#!/bin/bash
# Takes a picture of the window in demo mode (no LED controller needed).
#
#   tools/shot.sh NAME WIDTHxHEIGHT STATE [STEPS]   ->   target/ui/NAME.png
#
# STATE: new, static, rainbow, off, or a live pattern such as Comet or RainbowFlow
# STEPS: separated by ";": "c X Y" click, "s N X Y" scroll N notches there, "k KEY" press a
#        key, "m X Y" move the mouse, "w SECONDS" wait
#
# Example, the settings page: tools/shot.sh settings 480x780 Comet "c 446 39;w 1"
# Several can run at the same time. Build first: cargo build
if [ -z "$SHOT_INSIDE" ]; then
    SHOT_INSIDE=1 exec xvfb-run -a -s "-screen 0 1800x1200x24" "$0" "$@"
fi
source "$(dirname "$0")/common.sh"
DATA=$OUT/data-$1; rm -rf "$DATA"; mkdir -p "$DATA/led4asusdemo"
state "$3" > "$DATA/led4asusdemo/app.ron"
XDG_DATA_HOME=$DATA "$ROOT/target/debug/Led4Asus" --demo 2> "$OUT/$1.log" & APP=$!
for i in $(seq 40); do W=$(xdotool search --name '^Led4Asus demo$' | head -1); [ -n "$W" ] && break; sleep .2; done
xdotool windowmove "$W" 0 0 windowsize "$W" "${2%x*}" "${2#*x}"; sleep 1.5
IFS=';' read -ra steps <<< "$4"
for step in "${steps[@]}"; do
    read -r what a b c <<< "$step"
    case $what in
        c) xdotool mousemove "$a" "$b"; sleep .2; xdotool click 1; sleep .5 ;;
        s) xdotool mousemove "$b" "$c"; for i in $(seq "$a"); do xdotool click 5; sleep .05; done; sleep .8 ;;
        k) xdotool windowfocus "$W"; sleep .1; xdotool key "$a"; sleep .3 ;;
        m) xdotool mousemove "$a" "$b"; sleep .4 ;;
        w) sleep "$a" ;;
    esac
done
import -window root -crop "$2+0+0" +repage "$OUT/$1.png"
kill $APP; wait $APP 2>/dev/null; head -3 "$OUT/$1.log"

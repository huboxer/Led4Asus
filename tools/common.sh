# Shared by the scripts here. Runs the debug build on a hidden screen with its own settings.
ROOT=$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)
OUT=$ROOT/target/ui
export LIBGL_ALWAYS_SOFTWARE=1
unset WAYLAND_DISPLAY WAYLAND_SOCKET

# The remembered state of the window. "new" is a first run.
state() {
    local live='speed:100,second:(0,0,255),leds:12' look='effect:Some(Static),color:(255,128,0)' pattern=None
    case $1 in
        new) echo '{}'; return ;;
        static) ;;
        off) echo "{\"app\": \"(settings:(board:($look),components:($look),asleep:Unchanged,power:false),linked:true)\"}"; return ;;
        rainbow) look='effect:Some(Rainbow),color:(255,128,0)' ;;
        *) pattern="Some($1)" ;;
    esac
    echo "{\"app\": \"(settings:(board:($look),components:($look),asleep:Unchanged,live:(pattern:$pattern,$live)),linked:true)\"}"
}

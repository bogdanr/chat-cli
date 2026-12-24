#!/usr/bin/env bash
# Regenerates the pictures in assets/ from `chat-cli demo`, so they always show
# the current interface and never anyone's real chats:
#
#   cargo build --release -p chat-cli && scripts/screenshots.sh
#
# Runs kitty (for real terminal images) on a private X server, so nothing
# appears on your screen. Needs: kitty, Xvfb, ffmpeg, ImageMagick.
#
#   CHAT_CLI_BIN   binary to photograph (default: target/release/chat-cli)
#   OUT            output folder (default: assets)

set -euo pipefail
cd "$(dirname "$0")/.."

BIN=$(realpath "${CHAT_CLI_BIN:-target/release/chat-cli}")
OUT=${OUT:-assets}
WIDTH=1600
HEIGHT=900
FONT_SIZE=${FONT_SIZE:-15}

for tool in kitty Xvfb ffmpeg magick; do
    command -v "$tool" >/dev/null || {
        echo "$tool is required" >&2
        exit 1
    }
done
[ -x "$BIN" ] || {
    echo "$BIN not found; build it first" >&2
    exit 1
}
mkdir -p "$OUT"

work=$(mktemp -d)
pids=()
cleanup() {
    for pid in "${pids[@]}"; do kill "$pid" 2>/dev/null || true; done
    wait 2>/dev/null || true
    rm -rf "$work"
}
trap cleanup EXIT

# Xvfb picks a free display and reports it.
Xvfb -displayfd 3 -screen 0 "${WIDTH}x${HEIGHT}x24" -nolisten tcp 3>"$work/display" 2>/dev/null &
pids+=($!)
for _ in $(seq 100); do
    [ -s "$work/display" ] && break
    sleep 0.1
done
DISPLAY=:$(cat "$work/display")
export DISPLAY

cat >"$work/kitty.conf" <<EOF
font_family Liberation Mono
font_size $FONT_SIZE
background #11131a
foreground #d5d8e0
window_padding_width 6
hide_window_decorations yes
remember_window_size no
initial_window_width ${WIDTH}
initial_window_height ${HEIGHT}
cursor_blink_interval 0
enable_audio_bell no
update_check_interval 0
allow_remote_control socket-only
confirm_os_window_close 0
EOF

kitty_pid=
recorder=
socket=

# start_app: a fresh demo in a fresh terminal, with its own home folders so
# the settings of whoever runs this do not leak into the pictures.
start_app() {
    local home
    home=$(mktemp -d "$work/home.XXXX")
    socket=unix:$home/kitty.sock
    env -u WAYLAND_DISPLAY -u KITTY_WINDOW_ID -u NO_COLOR \
        LIBGL_ALWAYS_SOFTWARE=1 HOME="$home" TMPDIR="$home" \
        XDG_DATA_HOME="$home/data" XDG_CACHE_HOME="$home/cache" XDG_CONFIG_HOME="$home/config" \
        kitty --config "$work/kitty.conf" --listen-on "$socket" "$BIN" demo \
        >"$work/kitty.log" 2>&1 &
    kitty_pid=$!
    pids+=("$kitty_pid")
    for _ in $(seq 150); do
        if kitty @ --to "$socket" get-text 2>/dev/null | grep -q 'Family Weekend'; then
            sleep 2
            return
        fi
        sleep 0.2
    done
    echo "the app did not start:" >&2
    cat "$work/kitty.log" >&2
    exit 1
}

stop_app() {
    kill "$kitty_pid" 2>/dev/null || true
    wait "$kitty_pid" 2>/dev/null || true
}

keys() {
    local key
    for key in "$@"; do
        kitty @ --to "$socket" send-key "$key"
        sleep "${KEY_DELAY:-0.25}"
    done
}

type_text() {
    local text=$1 i
    for ((i = 0; i < ${#text}; i++)); do
        kitty @ --to "$socket" send-text -- "${text:i:1}"
        sleep 0.05
    done
}

# Rounded corners, so the picture sits well on GitHub's light and dark pages.
shot() {
    ffmpeg -v error -y -f x11grab -video_size "${WIDTH}x${HEIGHT}" -i "$DISPLAY" \
        -frames:v 1 "$work/shot.png"
    magick "$work/shot.png" \
        \( -size "${WIDTH}x${HEIGHT}" xc:black -fill white \
        -draw "roundrectangle 0,0 $((WIDTH - 1)),$((HEIGHT - 1)) 16,16" \) \
        -alpha off -compose CopyOpacity -composite -strip \
        -define png:compression-level=9 "$OUT/$1"
    echo "wrote $OUT/$1"
}

# record_start / record_stop FILE.gif: everything in between, as a GIF.
record_start() {
    ffmpeg -v error -y -f x11grab -framerate 10 -video_size "${WIDTH}x${HEIGHT}" -i "$DISPLAY" \
        -c:v ffv1 -pix_fmt bgr0 "$work/video.mkv" </dev/null &
    recorder=$!
    pids+=("$recorder")
    sleep 1
}

record_stop() {
    kill -INT "$recorder"
    wait "$recorder" 2>/dev/null || true
    ffmpeg -v error -y -i "$work/video.mkv" -filter_complex \
        "scale=1200:-1:flags=lanczos,split[a][b];[a]palettegen=max_colors=255:stats_mode=diff[p];[b][p]paletteuse=dither=none:diff_mode=rectangle" \
        "$OUT/$1"
    echo "wrote $OUT/$1"
}

# Steps from the chat list to an open thread in #project-chat-cli, given how
# many chats down the channel is.
open_thread() {
    local _
    for _ in $(seq "$1"); do keys down; done
    keys enter
    sleep 1.5
    KEY_DELAY=0.05 keys up up up up up enter
    sleep 0.6
    keys down enter
    sleep 1.5
}

# --- The tour at the top of the README.
start_app
record_start
sleep 2
keys down
sleep 1
keys enter
sleep 1
type_text "Looks great :tad"
sleep 1
keys enter
sleep 0.6
keys enter
sleep 1.5
keys left left
open_thread 1
sleep 2.5
record_stop demo.gif
stop_app

# --- A WhatsApp group: poll, reactions, photo, gallery, members.
start_app
keys enter
sleep 1
shot conversation.png
stop_app

# --- A Slack channel with a thread open beside it.
start_app
open_thread 5
shot thread.png
stop_app

# --- Four of the themes, from the settings list (Theme is its second row).
start_app
keys enter ctrl+s down
tiles=()
for theme in light contrast whatsapp slack; do
    keys enter escape
    # Themes color the text and keep the terminal's own background.
    if [ "$theme" = light ]; then
        kitty @ --to "$socket" set-colors background=#fbfbfd foreground=#24262e
    else
        kitty @ --to "$socket" set-colors background=#11131a foreground=#d5d8e0
    fi
    sleep 1.5
    shot "theme-$theme.png" >/dev/null
    mv "$OUT/theme-$theme.png" "$work/"
    tiles+=("$work/theme-$theme.png")
    keys ctrl+s down
done
stop_app
magick \( "${tiles[0]}" "${tiles[1]}" +append \) \( "${tiles[2]}" "${tiles[3]}" +append \) \
    -append -resize 1600x -strip "$OUT/themes.png"
echo "wrote $OUT/themes.png"

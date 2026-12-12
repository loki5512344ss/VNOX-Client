#!/usr/bin/env bash
# Render an offline preview on a private X server, never on the user's desktop.
set -euo pipefail
usage() {
    echo "Usage: $0 [--theme <id>] [--style minimal|modern] [--size 1280x800|1000x700] [--renderer software|femtovg] [--binary <path>] <connect|home|chat|dm|voice|voice-share|forum|settings|appearance> <out.png>" >&2
    exit 2
}
theme= style= size= renderer=software binary_override=
positionals=()
while (( $# )); do
    case "$1" in
        --theme|--style|--size|--renderer|--binary)
            [[ $# -ge 2 && -n "$2" && "$2" != --* ]] || usage
            case "$1" in
                --theme) [[ -z "$theme" ]] || usage; theme=$2 ;;
                --style) [[ -z "$style" && "$2" =~ ^(minimal|modern)$ ]] || usage; style=$2 ;;
                --size) [[ -z "$size" && "$2" =~ ^(1280x800|1000x700)$ ]] || usage; size=$2 ;;
                --renderer) [[ "$2" =~ ^(software|femtovg)$ ]] || usage; renderer=$2 ;;
                --binary) [[ -z "$binary_override" ]] || usage; binary_override=$2 ;;
            esac
            shift 2 ;;
        -*) usage ;;
        *) positionals+=("$1"); shift ;;
    esac
done
[[ ${#positionals[@]} == 2 && "${positionals[1]}" == *.png ]] || usage
case "${positionals[0]}" in
    connect|home|chat|dm|voice|voice-share|forum|settings|appearance) ;;
    *) usage ;;
esac

script_dir=$(cd -- "$(dirname -- "${BASH_SOURCE[0]}")" && pwd)
project_dir=$(dirname -- "$script_dir")
screen=${positionals[0]}
output=$(realpath -m -- "${positionals[1]}")
preview_args=()
[[ -z "$theme" ]] || preview_args+=(--theme "$theme")
[[ -z "$style" ]] || preview_args+=(--style "$style")
[[ -z "$size" ]] || preview_args+=(--size "$size")
runner_args=("$screen" "$output" "${preview_args[@]}")
[[ "$renderer" == software ]] || runner_args+=(--renderer "$renderer")
if [[ -n "$binary_override" ]]; then
    binary_override=$(realpath -m -- "$binary_override")
    [[ -x "$binary_override" ]] || { echo 'Preview binary must be executable' >&2; exit 1; }
    runner_args+=(--binary "$binary_override")
fi
if [[ -z "$binary_override" ]] && ! cargo --version >/dev/null 2>&1; then
    command -v nix >/dev/null || { echo 'A working Cargo toolchain is required' >&2; exit 1; }
    [[ ${VNOX_SCREENSHOT_DEV:-0} != 1 ]] || { echo 'Cargo unavailable in devShell' >&2; exit 1; }
    exec nix develop --no-write-lock-file "$project_dir" --command env VNOX_SCREENSHOT_DEV=1 \
        bash "$script_dir/ui-screenshot.sh" "${runner_args[@]}"
fi
if ! command -v Xvfb >/dev/null || ! command -v import >/dev/null; then
    command -v nix >/dev/null || { echo 'Xvfb and ImageMagick (or Nix) are required' >&2; exit 1; }
    [[ ${VNOX_SCREENSHOT_NIX:-0} != 1 ]] || { echo 'Nix did not provide Xvfb/import' >&2; exit 1; }
    exec nix shell nixpkgs#xvfb nixpkgs#imagemagick --command \
        env VNOX_SCREENSHOT_NIX=1 bash "$script_dir/ui-screenshot.sh" "${runner_args[@]}"
fi

# Resolve before isolating HOME, because Nix uses the user's registry/cache.
runtime_libs=${LD_LIBRARY_PATH:-}
if command -v nix >/dev/null; then
    xkb_path=$(nix build --no-link --print-out-paths nixpkgs#libxkbcommon)
    runtime_libs="$xkb_path/lib${runtime_libs:+:$runtime_libs}"
fi
cd -- "$project_dir"
binary=$binary_override
if [[ -z "$binary" ]]; then
    command -v choom >/dev/null || { echo 'choom is required for preview builds' >&2; exit 1; }
    build_output=$(CARGO_BUILD_JOBS=4 choom -n 800 -- cargo build --example ui_preview --message-format=json-render-diagnostics)
    # Cargo reports the actual executable, including configured target triples/directories.
    binary=$(printf '%s\n' "$build_output" | sed -n \
        '/"reason":"compiler-artifact"/ { /"name":"ui_preview"/ s/.*"executable":"\([^"]*\)".*/\1/p; }' | tail -n 1)
fi
[[ -x "$binary" ]] || { echo "Preview executable not found: $binary" >&2; exit 1; }

scratch=$(mktemp -d "${TMPDIR:-/tmp}/vnox-ui-shot.XXXXXXXX")
xvfb_pid=
preview_pid=
capture_pid=
cleanup() {
    [[ -z "$capture_pid" ]] || kill "$capture_pid" 2>/dev/null || true
    [[ -z "$preview_pid" ]] || kill "$preview_pid" 2>/dev/null || true
    [[ -z "$xvfb_pid" ]] || kill "$xvfb_pid" 2>/dev/null || true
    [[ -z "$capture_pid" ]] || wait "$capture_pid" 2>/dev/null || true
    [[ -z "$preview_pid" ]] || wait "$preview_pid" 2>/dev/null || true
    [[ -z "$xvfb_pid" ]] || wait "$xvfb_pid" 2>/dev/null || true
    rm -rf -- "$scratch"
}
trap cleanup EXIT
trap 'exit 130' INT
trap 'exit 143' TERM
mkdir -p -- "$scratch"/{home,config,cache,data,state,runtime} "$(dirname -- "$output")"
chmod 700 "$scratch/runtime"
# Never allocate desktop display numbers. Treat even stale locks/symlinks as occupied.
# Xvfb owns its socket lifecycle; do not remove any X11 sockets or lock files here.
display_ready=false
for ((display_number=90; display_number<=199; display_number++)); do
    socket="/tmp/.X11-unix/X${display_number}"
    lock="/tmp/.X${display_number}-lock"
    [[ ! -e "$socket" && ! -L "$socket" && ! -e "$lock" && ! -L "$lock" ]] || continue
    # Probes may precede winit; keep the private server from resetting.
    Xvfb ":$display_number" -screen 0 "${size:-1280x800}x24" -nolisten tcp -ac -noreset \
        >"$scratch/xvfb.log" 2>&1 &
    xvfb_pid=$!
    for ((attempt=0; attempt<100; attempt++)); do
        kill -0 "$xvfb_pid" 2>/dev/null || break
        if [[ -S "$socket" || -e "$socket" ]]; then
            display_ready=true
            break
        fi
        sleep 0.1
    done
    [[ "$display_ready" != true ]] || break
    kill "$xvfb_pid" 2>/dev/null || true
    wait "$xvfb_pid" 2>/dev/null || true
    xvfb_pid=
done
[[ "$display_ready" == true ]] || { echo 'No available Xvfb display in 90–199' >&2; cat "$scratch/xvfb.log" 2>/dev/null || true; exit 1; }
DISPLAY=":$display_number"
export DISPLAY

# Only the preview inherits these values; Cargo/Nix retain their build environment.
env -u WAYLAND_DISPLAY -u WAYLAND_SOCKET -u XAUTHORITY -u DBUS_SESSION_BUS_ADDRESS \
    -u SESSION_MANAGER -u XDG_CURRENT_DESKTOP -u XDG_SESSION_DESKTOP \
    HOME="$scratch/home" XDG_CONFIG_HOME="$scratch/config" XDG_CACHE_HOME="$scratch/cache" \
    XDG_DATA_HOME="$scratch/data" XDG_STATE_HOME="$scratch/state" XDG_RUNTIME_DIR="$scratch/runtime" \
    XDG_CONFIG_DIRS="$scratch/config" XDG_DATA_DIRS="$scratch/data" \
    XDG_SESSION_TYPE=x11 WINIT_UNIX_BACKEND=x11 SLINT_BACKEND="winit-$renderer" SLINT_SCALE_FACTOR=1 \
    LD_LIBRARY_PATH="$runtime_libs" "$binary" --screen "$screen" "${preview_args[@]}" >"$scratch/preview.log" 2>&1 &
preview_pid=$!

# Wait for a mapped window and two equal frames; fail promptly if the preview dies.
ready=false
for ((attempt=0; attempt<100; attempt++)); do
    kill -0 "$preview_pid" 2>/dev/null || { cat "$scratch/preview.log" >&2; exit 1; }
    if timeout 2 import -window Vnox -strip "$scratch/frame.png" 2>/dev/null; then
        if [[ -f "$scratch/previous.png" ]] && cmp -s "$scratch/frame.png" "$scratch/previous.png"; then
            ready=true
            break
        fi
        cp -- "$scratch/frame.png" "$scratch/previous.png"
    fi
    sleep 0.2
done
if [[ "$ready" != true ]]; then
    echo 'Preview did not reach a stable rendered frame' >&2
    cat "$scratch/preview.log" >&2
    exit 1
fi
timeout 10 import -window root "$output" &
capture_pid=$!
wait "$capture_pid"
capture_pid=
echo "Saved $screen: $output"

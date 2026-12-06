#!/usr/bin/env bash
# Render an offline preview on a private X server, never on the user's desktop.
set -euo pipefail
usage() {
    echo "Usage: $0 <connect|home|chat|dm|voice|forum|settings> <out.png>" >&2
    exit 2
}
[[ $# == 2 && "$2" == *.png ]] || usage
case "$1" in
    connect|home|chat|dm|voice|forum|settings) ;;
    *) usage ;;
esac

script_dir=$(cd -- "$(dirname -- "${BASH_SOURCE[0]}")" && pwd)
project_dir=$(dirname -- "$script_dir")
screen=$1
output=$(realpath -m -- "$2")
if ! cargo --version >/dev/null 2>&1; then
    command -v nix >/dev/null || { echo 'A working Cargo toolchain is required' >&2; exit 1; }
    [[ ${VNOX_SCREENSHOT_DEV:-0} != 1 ]] || { echo 'Cargo unavailable in devShell' >&2; exit 1; }
    exec nix develop --no-write-lock-file "$project_dir" --command env VNOX_SCREENSHOT_DEV=1 \
        bash "$script_dir/ui-screenshot.sh" "$screen" "$output"
fi
if ! command -v Xvfb >/dev/null || ! command -v import >/dev/null; then
    command -v nix >/dev/null || { echo 'Xvfb and ImageMagick (or Nix) are required' >&2; exit 1; }
    [[ ${VNOX_SCREENSHOT_NIX:-0} != 1 ]] || { echo 'Nix did not provide Xvfb/import' >&2; exit 1; }
    exec nix shell nixpkgs#xvfb nixpkgs#imagemagick --command \
        env VNOX_SCREENSHOT_NIX=1 bash "$script_dir/ui-screenshot.sh" "$screen" "$output"
fi

# Resolve before isolating HOME, because Nix uses the user's registry/cache.
runtime_libs=${LD_LIBRARY_PATH:-}
if command -v nix >/dev/null; then
    xkb_path=$(nix build --no-link --print-out-paths nixpkgs#libxkbcommon)
    runtime_libs="$xkb_path/lib${runtime_libs:+:$runtime_libs}"
fi
cd -- "$project_dir"
build_output=$(cargo build --example ui_preview --message-format=json-render-diagnostics)
# Cargo reports the actual executable, including configured target triples/directories.
binary=$(printf '%s\n' "$build_output" | sed -n \
    '/"reason":"compiler-artifact"/ { /"name":"ui_preview"/ s/.*"executable":"\([^"]*\)".*/\1/p; }' | tail -n 1)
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
# Probes may be the only client before winit connects; keep Xvfb from resetting.
Xvfb -displayfd 3 -screen 0 1280x800x24 -nolisten tcp -ac -noreset \
    3>"$scratch/display" >"$scratch/xvfb.log" 2>&1 &
xvfb_pid=$!
for ((attempt=0; attempt<100; attempt++)); do
    [[ ! -s "$scratch/display" ]] || break
    kill -0 "$xvfb_pid" 2>/dev/null || { cat "$scratch/xvfb.log" >&2; exit 1; }
    sleep 0.1
done
[[ -s "$scratch/display" ]] || { echo 'Xvfb startup timed out' >&2; exit 1; }
DISPLAY=":$(cat "$scratch/display")"
export DISPLAY

# Only the preview inherits these values; Cargo/Nix retain their build environment.
env -u WAYLAND_DISPLAY -u WAYLAND_SOCKET -u XAUTHORITY -u DBUS_SESSION_BUS_ADDRESS \
    -u SESSION_MANAGER -u XDG_CURRENT_DESKTOP -u XDG_SESSION_DESKTOP \
    HOME="$scratch/home" XDG_CONFIG_HOME="$scratch/config" XDG_CACHE_HOME="$scratch/cache" \
    XDG_DATA_HOME="$scratch/data" XDG_STATE_HOME="$scratch/state" XDG_RUNTIME_DIR="$scratch/runtime" \
    XDG_CONFIG_DIRS="$scratch/config" XDG_DATA_DIRS="$scratch/data" \
    XDG_SESSION_TYPE=x11 WINIT_UNIX_BACKEND=x11 SLINT_BACKEND=winit-software \
    LD_LIBRARY_PATH="$runtime_libs" "$binary" --screen "$screen" >"$scratch/preview.log" 2>&1 &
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

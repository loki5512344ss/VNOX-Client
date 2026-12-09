#!/usr/bin/env bash
# Stub external processes to verify Cargo artifact selection and lifecycle contracts.
set -euo pipefail
root=$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)
fixture=$(mktemp -d "${TMPDIR:-/tmp}/vnox-shot-test.XXXXXXXX")
trap 'rm -rf -- "$fixture"' EXIT
mkdir -p "$fixture"/{scripts,bin,tmp,x11,'custom target/debug/examples'}
# Redirect only the test copy's X11 paths; never create/remove host sockets or locks.
sed -e "s|/tmp/\.X11-unix|$fixture/x11|g" -e "s|/tmp/\.X|$fixture/.X|g" \
    "$root/scripts/ui-screenshot.sh" > "$fixture/scripts/ui-screenshot.sh"
touch "$fixture/x11/X90" "$fixture/.X91-lock" "$fixture/x11/X0"
export SHOT_FIXTURE="$fixture"
cat > "$fixture/bin/cargo" <<'SH'
#!/usr/bin/env bash
case "$1" in
    --version) [[ ${SHOT_NO_CARGO:-0} != 1 ]] || exit 1; echo 'cargo fixture' ;;
    build) [[ ${CARGO_BUILD_JOBS:-} == 4 && ${SHOT_CHOOM:-} == 800 ]] || exit 1; printf '{"reason":"compiler-artifact","target":{"kind":["example"],"name":"ui_preview"},"executable":"%s/custom target/debug/examples/ui_preview"}\n' "$SHOT_FIXTURE" ;;
    metadata) printf '{"target_directory":"%s/wrong-target"}\n' "$SHOT_FIXTURE" ;;
    *) exit 1 ;;
esac
SH
cat > "$fixture/bin/nix" <<'SH'
#!/usr/bin/env bash
if [[ "$1" == develop || "$1" == shell ]]; then
    printf '%s\n' "$@" > "$SHOT_FIXTURE/nix.args"
    exit 0
fi
echo /unused-runtime
SH
cat > "$fixture/bin/choom" <<'SH'
#!/usr/bin/env bash
[[ "$1" == -n && "$2" == 800 && "$3" == -- ]] || exit 1
export SHOT_CHOOM=800
shift 3
exec "$@"
SH
cat > "$fixture/bin/Xvfb" <<'SH'
#!/usr/bin/env bash
[[ " $* " == *' -noreset '* ]] || exit 1
[[ " $* " == *" -screen 0 ${SHOT_SIZE:-1280x800}x24 "* ]] || exit 1
[[ "$1" =~ ^:([0-9]+)$ ]] || { echo 'FAIL: Xvfb requires an explicit display' >&2; exit 1; }
display_number=${BASH_REMATCH[1]}
(( display_number >= 90 && display_number <= 199 )) || exit 1
[[ " $* " != *' -displayfd '* ]] || exit 1
printf '%s\n' "$1" >> "$SHOT_FIXTURE/displays"
# Simulate a candidate lost between the availability check and server startup.
[[ "$1" != :92 ]] || exit 1
echo $$ > "$SHOT_FIXTURE/xvfb.pid"
touch "$SHOT_FIXTURE/x11/X$display_number"
trap 'rm -f -- "$SHOT_FIXTURE/x11/X$display_number"; exit' TERM INT
while true; do sleep 0.1; done
SH
cat > "$fixture/bin/import" <<'SH'
#!/usr/bin/env bash
if [[ ${SHOT_BLOCK_CAPTURE:-0} == 1 && "$2" == root ]]; then
    echo $$ > "$SHOT_FIXTURE/capture.pid"
    exec sleep 60
fi
printf 'stable fixture frame\n' > "${!#}"
SH
cat > "$fixture/custom target/debug/examples/ui_preview" <<'SH'
#!/usr/bin/env bash
set -eu
echo $$ > "$SHOT_FIXTURE/preview.pid"
[[ "$1" == --screen && "$2" == chat && "$SLINT_BACKEND" == "winit-${SHOT_RENDERER:-software}" && "$DISPLAY" == :93 ]]
[[ "$SLINT_SCALE_FACTOR" == 1 ]]
shift 2
printf '%s\n' "$@" > "$SHOT_FIXTURE/preview.args"
[[ "$HOME" == "$SHOT_FIXTURE"/tmp/*/home ]]
[[ "$XDG_CONFIG_HOME" == "$SHOT_FIXTURE"/tmp/*/config ]]
[[ "$XDG_DATA_HOME" == "$SHOT_FIXTURE"/tmp/*/data ]]
[[ "$XDG_CONFIG_DIRS" == "$XDG_CONFIG_HOME" && "$XDG_DATA_DIRS" == "$XDG_DATA_HOME" ]]
[[ -z ${WAYLAND_DISPLAY:-} && -z ${DBUS_SESSION_BUS_ADDRESS:-} && -z ${XAUTHORITY:-} ]]
[[ "$LD_LIBRARY_PATH" == /unused-runtime/lib* ]]
touch "$SHOT_FIXTURE/isolated"
exec sleep 60
SH
chmod +x "$fixture/bin/"* "$fixture/custom target/debug/examples/ui_preview"
env PATH="$fixture/bin:$PATH" TMPDIR="$fixture/tmp" WAYLAND_DISPLAY=unsafe \
    XAUTHORITY=/real/profile DBUS_SESSION_BUS_ADDRESS=unsafe \
    bash "$fixture/scripts/ui-screenshot.sh" chat "$fixture/out space.png"
[[ -s "$fixture/out space.png" && -e "$fixture/isolated" ]]
for process in xvfb preview; do
    pid=$(cat "$fixture/$process.pid")
    if kill -0 "$pid" 2>/dev/null; then
        echo "FAIL: leaked $process PID $pid" >&2
        exit 1
    fi
done
[[ -z $(find "$fixture/tmp" -mindepth 1 -print -quit) ]]
echo 'PASS: Cargo artifact path, isolated environment, screenshot path with spaces, process/scratch cleanup'

check_selectors() {
    env PATH="$fixture/bin:$PATH" TMPDIR="$fixture/tmp" \
        bash "$fixture/scripts/ui-screenshot.sh" "$@"
    [[ $(cat "$fixture/preview.args") == $'--theme\nlight\n--style\nmodern' ]]
}
check_selectors --theme light --style modern chat "$fixture/selected.png"
check_selectors chat "$fixture/selected.png" --style modern --theme light
env PATH="$fixture/bin:$PATH" TMPDIR="$fixture/tmp" \
    bash "$fixture/scripts/ui-screenshot.sh" chat "$fixture/theme.png" --theme black
[[ $(cat "$fixture/preview.args") == $'--theme\nblack' ]]
env PATH="$fixture/bin:$PATH" TMPDIR="$fixture/tmp" \
    bash "$fixture/scripts/ui-screenshot.sh" --style minimal chat "$fixture/style.png"
[[ $(cat "$fixture/preview.args") == $'--style\nminimal' ]]
echo 'PASS: optional theme/style selectors reach preview independently and in either position'

for renderer in software femtovg; do
    for size in 1280x800 1000x700; do
        env PATH="$fixture/bin:$PATH" TMPDIR="$fixture/tmp" SHOT_SIZE="$size" SHOT_RENDERER="$renderer" \
            bash "$fixture/scripts/ui-screenshot.sh" --size "$size" chat "$fixture/sized.png" --renderer "$renderer"
        [[ $(cat "$fixture/preview.args") == "$(printf '%s\n' --size "$size")" ]]
    done
done
echo 'PASS: both viewport sizes and renderers reach Xvfb and preview'

env PATH="$fixture/bin:$PATH" TMPDIR="$fixture/tmp" SHOT_NO_CARGO=1 \
    bash "$fixture/scripts/ui-screenshot.sh" chat "$fixture/prebuilt.png" \
    --binary "$fixture/custom target/debug/examples/ui_preview"
echo 'PASS: prebuilt executable bypasses Cargo and devShell discovery'

# Limit PATH so the second Nix branch cannot discover host Xvfb/import.
mkdir "$fixture/reexec-bin"
for tool in bash dirname realpath; do
    ln -s "$(command -v "$tool")" "$fixture/reexec-bin/$tool"
done
ln -s "$fixture/bin/cargo" "$fixture/reexec-bin/cargo"
ln -s "$fixture/bin/nix" "$fixture/reexec-bin/nix"
for mode in develop shell; do
    no_cargo=0
    [[ "$mode" != develop ]] || no_cargo=1
    env PATH="$fixture/reexec-bin" SHOT_NO_CARGO="$no_cargo" \
        bash "$fixture/scripts/ui-screenshot.sh" --theme light chat "$fixture/reexec space.png" --style modern
    [[ $(head -n 1 "$fixture/nix.args") == "$mode" ]]
    [[ $(tail -n 6 "$fixture/nix.args") == "$(printf '%s\n' chat "$fixture/reexec space.png" --theme light --style modern)" ]]
done
echo 'PASS: both Nix re-exec paths preserve selectors and positional arguments'

env PATH="$fixture/reexec-bin" SHOT_NO_CARGO=1 \
    bash "$fixture/scripts/ui-screenshot.sh" --size 1000x700 chat "$fixture/reexec space.png" \
    --renderer femtovg --theme light --style modern
[[ $(head -n 1 "$fixture/nix.args") == develop ]]
[[ $(tail -n 10 "$fixture/nix.args") == "$(printf '%s\n' chat "$fixture/reexec space.png" --theme light --style modern --size 1000x700 --renderer femtovg)" ]]
env PATH="$fixture/reexec-bin" SHOT_NO_CARGO=1 \
    bash "$fixture/scripts/ui-screenshot.sh" chat "$fixture/reexec space.png" --size 1000x700 \
    --renderer femtovg --binary "$fixture/custom target/debug/examples/ui_preview"
[[ $(head -n 1 "$fixture/nix.args") == shell ]]
[[ $(tail -n 8 "$fixture/nix.args") == "$(printf '%s\n' chat "$fixture/reexec space.png" --size 1000x700 --renderer femtovg --binary "$fixture/custom target/debug/examples/ui_preview")" ]]
echo 'PASS: Nix re-exec preserves viewport, renderer and prebuilt executable paths'

# SIGTERM must interrupt a blocked root capture and reap its managed children.
env PATH="$fixture/bin:$PATH" TMPDIR="$fixture/tmp" SHOT_BLOCK_CAPTURE=1 \
    bash "$fixture/scripts/ui-screenshot.sh" chat "$fixture/interrupted.png" &
screenshot_pid=$!
for ((attempt=0; attempt<100; attempt++)); do
    [[ ! -s "$fixture/capture.pid" ]] || break
    sleep 0.05
done
if [[ ! -s "$fixture/capture.pid" ]]; then
    kill "$screenshot_pid" 2>/dev/null || true
    wait "$screenshot_pid" 2>/dev/null || true
    echo 'FAIL: did not reach root capture' >&2
    exit 1
fi
kill -TERM "$screenshot_pid"
if ! timeout 3 tail --pid="$screenshot_pid" -f /dev/null; then
    kill -TERM "$(cat "$fixture/capture.pid")" 2>/dev/null || true
    wait "$screenshot_pid" 2>/dev/null || true
    echo 'FAIL: SIGTERM did not interrupt root capture promptly' >&2
    exit 1
fi
status=0
wait "$screenshot_pid" || status=$?
[[ "$status" == 143 ]]
for process in xvfb preview capture; do
    pid=$(cat "$fixture/$process.pid")
    if kill -0 "$pid" 2>/dev/null; then
        echo "FAIL: leaked $process after SIGTERM: $pid" >&2
        exit 1
    fi
done
[[ -z $(find "$fixture/tmp" -mindepth 1 -print -quit) ]]
echo 'PASS: SIGTERM interrupts root capture and cleans children/scratch'

[[ -f "$fixture/x11/X0" && -f "$fixture/x11/X90" && -f "$fixture/.X91-lock" ]]
[[ ! -e "$fixture/x11/X93" ]]
while read -r display; do [[ "$display" == :92 || "$display" == :93 ]]; done < "$fixture/displays"
for ((number=90; number<=199; number++)); do touch "$fixture/.X${number}-lock"; done
before=$(wc -l < "$fixture/displays")
status=0
env PATH="$fixture/bin:$PATH" TMPDIR="$fixture/tmp" \
    bash "$fixture/scripts/ui-screenshot.sh" chat "$fixture/exhausted.png" > "$fixture/exhausted.log" 2>&1 || status=$?
[[ "$status" == 1 && $(wc -l < "$fixture/displays") == "$before" ]]
[[ $(cat "$fixture/exhausted.log") == *'90–199'* ]]
[[ -f "$fixture/x11/X0" && -f "$fixture/x11/X90" && -f "$fixture/.X91-lock" ]]
echo 'PASS: displays restricted to 90–199, occupied socket/lock skipped, startup race retried, exhaustion fails without touching foreign files'

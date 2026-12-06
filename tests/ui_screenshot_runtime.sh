#!/usr/bin/env bash
# Stub external processes to verify Cargo artifact selection and lifecycle contracts.
set -euo pipefail
root=$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)
fixture=$(mktemp -d "${TMPDIR:-/tmp}/vnox-shot-test.XXXXXXXX")
trap 'rm -rf -- "$fixture"' EXIT
mkdir -p "$fixture"/{scripts,bin,tmp,'custom target/debug/examples'}
cp "$root/scripts/ui-screenshot.sh" "$fixture/scripts/"
export SHOT_FIXTURE="$fixture"
cat > "$fixture/bin/cargo" <<'SH'
#!/usr/bin/env bash
case "$1" in
    --version) echo 'cargo fixture' ;;
    build) printf '{"reason":"compiler-artifact","target":{"kind":["example"],"name":"ui_preview"},"executable":"%s/custom target/debug/examples/ui_preview"}\n' "$SHOT_FIXTURE" ;;
    metadata) printf '{"target_directory":"%s/wrong-target"}\n' "$SHOT_FIXTURE" ;;
    *) exit 1 ;;
esac
SH
cat > "$fixture/bin/nix" <<'SH'
#!/usr/bin/env bash
echo /unused-runtime
SH
cat > "$fixture/bin/Xvfb" <<'SH'
#!/usr/bin/env bash
[[ " $* " == *' -noreset '* ]] || exit 1
echo $$ > "$SHOT_FIXTURE/xvfb.pid"
echo 99 >&3
exec sleep 60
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
[[ "$1" == --screen && "$2" == chat && "$SLINT_BACKEND" == winit-software && "$DISPLAY" == :99 ]]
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

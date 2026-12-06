#!/usr/bin/env bash
set -euo pipefail
script="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)/scripts/ui-screenshot.sh"
expect_usage() {
    local output status=0
    output=$(bash "$script" "$@" 2>&1) || status=$?
    [[ "$status" == 2 ]] || {
        echo "FAIL: expected usage exit 2, got $status for: $*" >&2
        exit 1
    }
    [[ "$output" == *Usage:* ]] || {
        echo "FAIL: missing usage for '$*': $output" >&2
        exit 1
    }
}
expect_usage
expect_usage chat
expect_usage invalid /tmp/opencode/invalid.png
expect_usage chat /tmp/opencode/invalid.jpg
expect_usage chat /tmp/opencode/invalid.png extra
echo 'PASS: screenshot argument validation (missing arguments, screen, PNG extension)'

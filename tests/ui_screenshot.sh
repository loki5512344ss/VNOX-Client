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
expect_usage invalid /tmp/vnox/invalid.png
expect_usage chat /tmp/vnox/invalid.jpg
expect_usage chat /tmp/vnox/invalid.png extra
expect_usage --theme
expect_usage chat /tmp/vnox/invalid.png --theme
expect_usage chat /tmp/vnox/invalid.png --theme ''
expect_usage chat /tmp/vnox/invalid.png --style
expect_usage chat /tmp/vnox/invalid.png --style invalid
expect_usage chat /tmp/vnox/invalid.png --unknown black
expect_usage chat /tmp/vnox/invalid.png --size
expect_usage chat /tmp/vnox/invalid.png --size 800x600
expect_usage chat /tmp/vnox/invalid.png --renderer
expect_usage chat /tmp/vnox/invalid.png --renderer skia
expect_usage chat /tmp/vnox/invalid.png --binary
expect_usage chat /tmp/vnox/invalid.png --theme light --theme black
echo 'PASS: screenshot argument validation (missing arguments, screen, PNG extension)'

# Compile only the standard-library CLI parser; never start Cargo or the UI.
command -v rustc >/dev/null || { echo 'rustc is required for preview CLI checks' >&2; exit 1; }
fixture=$(mktemp -d "${TMPDIR:-/tmp}/vnox-shot-cli.XXXXXXXX")
trap 'rm -rf -- "$fixture"' EXIT
root=$(dirname "$(dirname "$script")")
cat > "$fixture/cli_tests.rs" <<RS
#[path = "$root/examples/ui_preview/cli.rs"]
mod cli;
fn parse(args: &[&str]) -> cli::Options {
    cli::parse(args.iter().map(|arg| (*arg).to_owned())).unwrap().unwrap()
}
#[test]
fn viewport_sizes() {
    assert_eq!(parse(&[]).size, (1280, 800));
    assert_eq!(parse(&["--size", "1000x700"]).size, (1000, 700));
    assert_eq!(parse(&["--size", "1280x800"]).size, (1280, 800));
}
#[test]
fn invalid_viewport_sizes() {
    for args in [vec!["--size"], vec!["--size", "800x600"],
        vec!["--size", "1000x700", "--size", "1280x800"]] {
        assert!(cli::parse(args.into_iter().map(str::to_owned)).is_err());
    }
}
RS
rustc --edition=2024 --test "$fixture/cli_tests.rs" -o "$fixture/cli_tests"
"$fixture/cli_tests"

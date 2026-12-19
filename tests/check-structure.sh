#!/usr/bin/env bash
# Exercise the real checker against isolated source trees.
set -euo pipefail
root=$(cd "$(dirname "$0")/.." && pwd)
fixture=$(mktemp -d "${TMPDIR:-/tmp}/vnox-structure.XXXXXX")
trap 'rm -rf -- "$fixture"' EXIT
mkdir -p "$fixture/scripts" "$fixture/src"
cp "$root/scripts/check-structure.sh" "$fixture/scripts/"

write_lines() {
    mkdir -p "$(dirname "$fixture/$1")"
    awk -v count="$2" 'BEGIN { for (i = 0; i < count; i++) print "fixture" }' > "$fixture/$1"
}

failures=0
check_run() {
    local label="$1" expected_status="$2" summary="$3" status=0 failed=0 annotation=error
    shift 3
    for option in "$@"; do
        if [[ "$option" == VNOX_STRUCTURE_MODE=warn ]]; then annotation=warning; fi
    done
    env -u VNOX_MAX_FILE_LINES -u VNOX_MAX_FILES_PER_DIR -u VNOX_STRUCTURE_MODE VNOX_MAX_FILES_PER_DIR=4 "$@" \
        bash "$fixture/scripts/check-structure.sh" > "$fixture/stdout" 2> "$fixture/stderr" || status=$?
    if [ "$status" -ne "$expected_status" ]; then
        printf 'FAIL %s: expected exit %s, got %s\n' "$label" "$expected_status" "$status"
        failed=1
    fi
    if ! grep -Fq "$summary" "$fixture/stdout"; then
        cat "$fixture/stdout"
        printf 'Missing summary: %s\n' "$summary"
        failed=1
    fi
    if grep -q '^::' "$fixture/stdout" && grep '^::' "$fixture/stdout" | grep -qv "^::$annotation file="; then
        failed=1
    fi
    if [ "$failed" -eq 0 ]; then
        printf 'PASS %s\n' "$label"
    else
        printf 'FAIL %s\n' "$label"
        failures=$((failures + 1))
    fi
}

write_lines src/boundary.rs 300
write_lines src/boundary.slint 300
write_lines 'src/over limit.rs' 301
write_lines src/over.slint 301
write_lines src/ignored.txt 500
write_lines src/ignored.rs.bak 500
write_lines src/ignored.slint.bak 500
for excluded in target patches assets .cache nested/target nested/patches nested/assets nested/.cache; do
    write_lines "$excluded/ignored.rs" 500
    write_lines "$excluded/ignored.slint" 500
done
check_run 'default 300/error, extensions, boundary, exclusions' 1 'lines=2 files_per_dir=0 inline_tests=0 allow_reason=0 todo_links=0'
check_run 'explicit warn' 0 'lines=2' VNOX_STRUCTURE_MODE=warn
check_run 'error mode' 1 'lines=2' VNOX_STRUCTURE_MODE=error
check_run 'custom limit accepts exactly 301 lines' 0 'lines=0 files_per_dir=0 inline_tests=0 allow_reason=0 todo_links=0' VNOX_MAX_FILE_LINES=301
check_run 'error mode without violations' 0 'lines=0 files_per_dir=0 inline_tests=0 allow_reason=0 todo_links=0' VNOX_MAX_FILE_LINES=301 VNOX_STRUCTURE_MODE=error

mkdir -p "$fixture/examples/ui_preview" "$fixture/tests" "$fixture/protocol"
for name in one.rs two.slint three.proto four.rs five.proto; do
    : > "$fixture/examples/ui_preview/$name"
done
write_lines examples/ui_preview/data.tsv 500
check_run 'preview counted, proto counted, tsv excluded' 1 'lines=0 files_per_dir=1 inline_tests=0 allow_reason=0 todo_links=0' VNOX_MAX_FILE_LINES=301 VNOX_STRUCTURE_MODE=error
check_run 'custom directory limit' 0 'lines=0 files_per_dir=0 inline_tests=0 allow_reason=0 todo_links=0' VNOX_MAX_FILE_LINES=301 VNOX_MAX_FILES_PER_DIR=5

cat > "$fixture/src/boundary.rs" <<'RS'
#[cfg(test)] mod single { }
#[cfg(
    test
)]
#[allow(dead_code, reason = "fixture")]
mod arbitrary_name
{ }
#[cfg(test)]
#[path = "../tests/external.rs"]
mod external;
RS
cat > "$fixture/tests/external.rs" <<'RS'
#[cfg(test)] mod permitted { }
#[allow(dead_code)]
#![allow(
    unused
)]
#[allow(
    unused,
    reason = "justified"
)]
// TODO: missing tracking link
// FIXME (TODO.md): tracked
RS
cat > "$fixture/protocol/check.proto" <<'PROTO'
// FIXME untracked
// TODO (TODO.md): tracked
PROTO
cat > "$fixture/src/boundary.slint" <<'SLINT'
// TODO untracked
// FIXME (TODO.md): tracked
SLINT
check_run 'multiline inline bodies, test exemption, inner/outer allow, all source markers' 1 'lines=0 files_per_dir=1 inline_tests=2 allow_reason=2 todo_links=3' VNOX_MAX_FILE_LINES=301 VNOX_STRUCTURE_MODE=error
write_lines tests/large.rs 302
check_run 'tests still subject to size limit' 1 'lines=1 files_per_dir=1 inline_tests=2 allow_reason=2 todo_links=3' VNOX_MAX_FILE_LINES=301

mkdir -p "$fixture/src/attributes"
cat > "$fixture/src/attributes/check.rs" <<'RS'
// #[cfg(test)] mod comment_only { }
const EXAMPLE: &str = r#"#[allow(unused)] #[cfg(test)] mod text_only { }"#;
#[allow(
    unused // reason = "a comment is not a reason"
)]
fn unjustified() {}
#![allow(dead_code, reason = "generated [example]")]
#[cfg(test)]
#[path = "../../tests/external.rs"]
mod external;
RS
check_run 'production multiline allow, comments and string contents, external declaration' 1 'lines=1 files_per_dir=1 inline_tests=2 allow_reason=3 todo_links=3' VNOX_MAX_FILE_LINES=301 VNOX_STRUCTURE_MODE=error

mkdir -p "$fixture/protocol/many" "$fixture/tests/many"
for n in 1 2 3 4 5; do
    : > "$fixture/protocol/many/$n.proto"
    : > "$fixture/tests/many/$n.rs"
done
check_run 'proto-only and test directories obey file count' 1 'lines=1 files_per_dir=3 inline_tests=2 allow_reason=3 todo_links=3' VNOX_MAX_FILE_LINES=301 VNOX_STRUCTURE_MODE=error

printf 'TODO without link in documentation\n' > "$fixture/README.md"
printf 'FIXME without link in tracking document\n' > "$fixture/TODO.md"
for excluded in assets target patches .cache; do
    for n in 1 2 3 4 5; do
        printf '// TODO without link\n' > "$fixture/$excluded/$n.proto"
    done
done
check_run 'documentation and excluded source trees ignored by all rules' 1 'lines=1 files_per_dir=3 inline_tests=2 allow_reason=3 todo_links=3' VNOX_MAX_FILE_LINES=301 VNOX_STRUCTURE_MODE=error

cat >> "$fixture/src/attributes/check.rs" <<'RS'
#[cfg(test)]
mod missing_external_path;
#[path = "../../tests/external.rs"]
#[cfg(
    test
)]
mod external_with_path_first;
RS
check_run 'external test modules require path, either attribute order accepted' 1 'lines=1 files_per_dir=3 inline_tests=3 allow_reason=3 todo_links=3' VNOX_MAX_FILE_LINES=301 VNOX_STRUCTURE_MODE=error

# Isolate scanner regressions so an unrelated violation cannot hide a strict-mode miss.
fixture_original=$fixture
fixture="$fixture/regressions"
trap 'rm -rf -- "$fixture_original"' EXIT
mkdir -p "$fixture/scripts" "$fixture/src"
cp "$root/scripts/check-structure.sh" "$fixture/scripts/"
cat > "$fixture/src/sample.rs" <<'RS'
const QUOTE: char = '"';
const TEXT: &str = "#[allow(unused)] #[cfg(test)] mod fake {}";
RS
check_run 'quote char must not expose string attributes' 0 'lines=0 files_per_dir=0 inline_tests=0 allow_reason=0 todo_links=0' VNOX_STRUCTURE_MODE=error
cat > "$fixture/src/sample.rs" <<'RS'
const QUOTE: char = '"';
#[cfg(test)] mod real {}
const END: &str = "";
RS
check_run 'quote char must not hide real inline module' 1 'lines=0 files_per_dir=0 inline_tests=1 allow_reason=0 todo_links=0' VNOX_STRUCTURE_MODE=error
cat > "$fixture/src/sample.rs" <<'RS'
#[cfg(test,)] mod real {}
RS
check_run 'cfg test accepts trailing comma' 1 'lines=0 files_per_dir=0 inline_tests=1 allow_reason=0 todo_links=0' VNOX_STRUCTURE_MODE=error
cat > "$fixture/src/sample.rs" <<'RS'
#[cfg(test)] mod r#type {}
RS
check_run 'inline module accepts raw identifier' 1 'lines=0 files_per_dir=0 inline_tests=1 allow_reason=0 todo_links=0' VNOX_STRUCTURE_MODE=error
cat > "$fixture/src/sample.rs" <<'RS'
fn lifetime<'a>() {
    'outer: {
        #[cfg(test)] mod real {}
        let _: &'a str = "";
        let _: &'static str = "";
        break 'outer;
    }
}
const CHARS: &[char] = &['a', '\'', '\\', '\n', '\x22', '\u{22}', 'я'];
const BYTE: u8 = b'"';
const TEXT: &str = "#[cfg(test)] mod fake {}";
RS
check_run 'char escapes and unicode preserve lifetimes and labels' 1 'lines=0 files_per_dir=0 inline_tests=1 allow_reason=0 todo_links=0' VNOX_STRUCTURE_MODE=error

if [ "$failures" -ne 0 ]; then
    printf '%s fixture checks failed\n' "$failures" >&2
    exit 1
fi

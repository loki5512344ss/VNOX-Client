#!/usr/bin/env bash
# Structural guardrails. Requires Bash, find and Perl (including in CI).
# VNOX_MAX_FILE_LINES=300, VNOX_MAX_FILES_PER_DIR=4,
# VNOX_STRUCTURE_MODE=error (or warn for an explicit diagnostic-only run).
set -euo pipefail

export VNOX_MAX_FILE_LINES="${VNOX_MAX_FILE_LINES:-300}"
export VNOX_MAX_FILES_PER_DIR="${VNOX_MAX_FILES_PER_DIR:-4}"
export VNOX_STRUCTURE_MODE="${VNOX_STRUCTURE_MODE:-error}"
if [[ ! "$VNOX_MAX_FILE_LINES" =~ ^[1-9][0-9]*$ || ! "$VNOX_MAX_FILES_PER_DIR" =~ ^[1-9][0-9]*$ ]]; then
    echo 'Structure limits must be positive integers' >&2
    exit 2
fi
if [[ "$VNOX_STRUCTURE_MODE" != warn && "$VNOX_STRUCTURE_MODE" != error ]]; then
    echo 'VNOX_STRUCTURE_MODE must be warn or error' >&2
    exit 2
fi
cd "$(dirname "$0")/.."

mapfile -d '' -t files < <(find . -type d \( -name target -o -name patches -o -name assets -o -name .claude -o -name .git \) -prune -o \
    -type f \( -name '*.rs' -o -name '*.slint' -o -name '*.proto' \) -print0)

perl - "${files[@]}" <<'PERL'
use strict;
use warnings;
my @rules = qw(lines files_per_dir inline_tests allow_reason todo_links);
my %counts = map { $_ => 0 } @rules;
my %dirs;
my $max_lines = $ENV{VNOX_MAX_FILE_LINES};
my $max_files = $ENV{VNOX_MAX_FILES_PER_DIR};
sub report {
    my ($rule, $file, $line, $message) = @_;
    $counts{$rule}++;
    # Escape workflow annotation delimiters, including unusual filenames.
    $file =~ s/%/%25/g; $file =~ s/\r/%0D/g; $file =~ s/\n/%0A/g;
    $file =~ s/:/%3A/g; $file =~ s/,/%2C/g;
    my $severity = $ENV{VNOX_STRUCTURE_MODE} eq 'error' ? 'error' : 'warning';
    print "::$severity file=$file,line=$line\::$rule: $message\n";
}
for my $file (sort @ARGV) {
    (my $dir = $file) =~ s{/[^/]+$}{};
    $dirs{$dir}++;
    open my $fh, '<', $file or die "Cannot read $file: $!\n";
    local $/;
    my $text = <$fh> // '';
    close $fh;
    my $lines = () = $text =~ /\n/g;
    $lines++ if length($text) && $text !~ /\n\z/;
    report('lines', $file, 1, "$lines lines (max $max_lines)")
        if $file =~ /\.(?:rs|slint)\z/ && $lines > $max_lines;
    my $line = 0;
    for my $source_line (split /\n/, $text) {
        $line++;
        report('todo_links', $file, $line, 'TODO/FIXME requires a (TODO.md) link')
            if $source_line =~ /\b(?:TODO|FIXME)\b/ && $source_line !~ /\([^\)\n]*\bTODO\.md(?:#[^\)\s]*)?\)/;
    }
    next unless $file =~ /\.rs\z/;
    # Hide comments and literals, preserving newlines and attribute syntax.
    # Char literals require a closing quote after one character/escape: never eat lifetimes.
    # This is a lexical guard, not a complete Rust parser.
    my $code = $text;
    $code =~ s{('(?:\\(?:x[0-9a-fA-F]{2}|u\{[0-9a-fA-F_]+\}|[^\r\n])|[^'\\\r\n])'|r(\#*)".*?"\2|"(?:\\.|[^"\\])*"|//[^\n]*|/\*.*?\*/)}{
        my $token = $1;
        my $newlines = "\n" x ($token =~ tr/\n/\n/);
        $token =~ m{\A(?://|/\*)} ? " $newlines " : qq{"$newlines"};
    }gse;
    while ($code =~ /\#\s*!?\s*\[\s*allow\s*\((.*?)\)\s*\]/gs) {
        my ($body, $start) = ($1, $-[0]);
        my $number = 1 + (substr($code, 0, $start) =~ tr/\n/\n/);
        report('allow_reason', $file, $number, 'allow attribute requires reason = "..."')
            unless $body =~ /\breason\s*=\s*"/;
    }
    next if $file =~ m{(?:\A|/)tests/};
    while ($code =~ /((?:\#\s*\[[^\]]*\]\s*)+)(?:pub(?:\s*\([^)]*\))?\s+)?mod\s+(?:r\#)?\w+\s*([;{])/gs) {
        my ($attributes, $ending, $start) = ($1, $2, $-[0]);
        next unless $attributes =~ /\#\s*\[\s*cfg\s*\(\s*test\s*,?\s*\)\s*\]/s;
        my $number = 1 + (substr($code, 0, $start) =~ tr/\n/\n/);
        if ($ending eq '{') {
            report('inline_tests', $file, $number, 'move test module body to tests/');
        } elsif ($attributes !~ /\#\s*\[\s*path\s*=\s*"/s) {
            report('inline_tests', $file, $number, 'external test module requires #[path]');
        }
    }
}
for my $dir (sort keys %dirs) {
    report('files_per_dir', $dir, 1, "$dirs{$dir} source files (max $max_files)")
        if $dirs{$dir} > $max_files;
}
print 'Structure summary: ', join(' ', map { "$_=$counts{$_}" } @rules), "\n";
my $total = 0; $total += $_ for values %counts;
exit(($ENV{VNOX_STRUCTURE_MODE} eq 'error' && $total) ? 1 : 0);
PERL

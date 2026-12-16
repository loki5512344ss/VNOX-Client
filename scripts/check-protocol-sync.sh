#!/usr/bin/env bash
# Client and server LNEx v5 schemas must stay byte-identical.
set -euo pipefail
root=$(cd "$(dirname "$0")/.." && pwd)
client="$root/protocol/lnex/v5"
server="$root/../VNOX-Server/protocol/lnex/v5"
if [[ ! -d "$server" ]]; then
    echo "protocol sync skipped: adjacent VNOX-Server checkout not present"
    exit 0
fi
if ! diff -ru "$server" "$client"; then
    echo "protocol/lnex/v5 differs from VNOX-Server/protocol/lnex/v5" >&2
    exit 1
fi
echo "protocol/lnex/v5 matches VNOX-Server"

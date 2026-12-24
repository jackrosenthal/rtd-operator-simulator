#!/bin/bash
# Downloads the newest data release which this version of the game reads.
set -euo pipefail

out=${1:?usage: data.sh OUTPUT}
format=$(sed -n 's/.*FORMAT_VERSION: u32 = \(.*\);/\1/p' "$(dirname "$0")/../../crates/core/src/pack.rs")
url=$(curl -fsS "$FORGEJO_SERVER_URL/api/v1/repos/$FORGEJO_REPOSITORY/releases?limit=50" |
    jq -r --arg tag "data-$format." '
        map(select((.tag_name | startswith($tag)) and (.draft | not)))
        | sort_by(.tag_name) | last | .assets[]? | .browser_download_url
        | select(endswith(".tar.zst"))')
if [ -z "$url" ]; then
    echo "no release has data of format $format" >&2
    exit 1
fi
echo "$url"
curl -fSs --retry 5 -o "$out" "$url"

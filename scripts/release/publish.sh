#!/bin/bash
# Attaches downloads to the release of a tag, through Forgejo's API.
# Players see the release after `finish`.
set -euo pipefail

usage="usage: publish.sh draft TAG | attach RELEASE FILE | finish RELEASE"
api=$FORGEJO_SERVER_URL/api/v1/repos/$FORGEJO_REPOSITORY
call() {
    curl -sS --fail-with-body --retry 3 -H "Authorization: token $TOKEN" "$@"
}
json() { # METHOD PATH BODY
    call -X "$1" -H "Content-Type: application/json" -d "$3" "$api/$2"
}

case ${1:?$usage} in
draft)
    # A repeated run goes on with the release of the first.
    id=$(call "$api/releases?limit=50" |
        jq --arg tag "$2" 'map(select(.tag_name == $tag))[0].id // empty')
    if [ -z "$id" ]; then
        body=$(jq -n --arg tag "$2" --arg url "$FORGEJO_SERVER_URL/$FORGEJO_REPOSITORY" '{
            tag_name: $tag,
            name: "RTD Operator Simulator \($tag | ltrimstr("v"))",
            body: "Each download holds the whole game.  [How to start the game](\($url)/src/tag/\($tag)/docs/PLAYING.md#installing)",
            draft: true
        }')
        id=$(json POST releases "$body" | jq .id)
    fi
    echo "$id"
    ;;
attach)
    name=$(basename "$3")
    call "$api/releases/$2/assets" |
        jq --arg name "$name" '.[] | select(.name == $name) | .id' |
        while read -r old; do call -X DELETE "$api/releases/$2/assets/$old"; done
    call -F "attachment=@$3" "$api/releases/$2/assets?name=$name" | jq -r .browser_download_url
    ;;
finish)
    json PATCH "releases/$2" '{"draft": false}' | jq -r .html_url
    ;;
*)
    echo "$usage" >&2
    exit 1
    ;;
esac

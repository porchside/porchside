#!/bin/bash
# Checks that nothing is lost by a backup, a move or an update:
#
#   keeps.sh fill      sets up a new Porchside with a bit of everything
#   keeps.sh remember  notes what Porchside knows now
#   keeps.sh check     fails if anything is different, or can't be used any more
#
# KEEPS_CURL has extra options for curl, for addresses that only exist here.
set -euo pipefail
: "${PORCHSIDE_ADDRESS:=http://localhost:8080}" "${OWNER_PASSWORD:?}" "${KEEPS:=${RUNNER_TEMP:-/tmp}/keeps}"
mkdir -p "$KEEPS"

ask() { # ask <cookies> <method> <path> [json]
  # shellcheck disable=SC2086
  curl -sS --fail-with-body --max-time 60 ${KEEPS_CURL:-} -b "$KEEPS/$1" -c "$KEEPS/$1" \
    -X "$2" -H 'Content-Type: application/json' ${4:+-d "$4"} "$PORCHSIDE_ADDRESS/api/$3"
}
owner() { ask owner "$@"; }
sign_in() { # sign_in <cookies>
  ask "$1" POST login "$(jq -n '{name: "Alex", password: env.OWNER_PASSWORD}')" > /dev/null
}

fill() {
  owner POST setup "$(jq -n '{code: env.PORCHSIDE_SETUP_CODE, name: "Alex", password: env.OWNER_PASSWORD}')" > /dev/null
  fingerprint=$(owner POST devices/probe '{"host": "attic", "port": 22}' | jq -r .fingerprint)
  device=$(owner POST devices "$(jq -n --arg fingerprint "$fingerprint" \
    '{name: "Attic", host: "attic", port: 22, username: "maya", password: env.DEVICE_PASSWORD, $fingerprint}')" | jq .id)
  owner POST libraries "$(jq -n --argjson device_id "$device" \
    '{$device_id, path: "/home/maya/Movies", name: "Films", kind: "movies"}')" > /dev/null
  film=$(owner GET media | jq '.[0].id')
  owner PUT "media/$film/progress" '{"position": 61.5, "duration": 5400}' > /dev/null
  person=$(owner POST users "$(jq -n '{name: "Maya", password: env.OWNER_PASSWORD}')" | jq .id)
  owner PUT "devices/$device/access/$person" '{"files": "read", "terminal": false, "folder": "/home/maya/Movies"}' > /dev/null
  owner POST tokens '{"name": "Assistant"}' > /dev/null
}

# Everything people see, without what changes by itself.
everything() {
  for part in users devices libraries media tokens; do
    owner GET "$part" | jq -S --arg part "$part" '{($part): map(del(.online, .used_at, .watched_at))}'
  done
  for device in $(owner GET devices | jq '.[].id'); do
    owner GET "devices/$device/access" | jq -S --argjson device "$device" '{$device, access: .}'
  done
}

case $1 in
fill) fill ;;
remember)
  # With a sign-in of its own, so that the check also shows people stay signed in.
  sign_in owner
  everything > "$KEEPS/before.json"
  jq -c 'del(.device) | map_values(length)' "$KEEPS/before.json"
  ;;
check)
  everything > "$KEEPS/after.json"
  # A newer version may know more about something, but nothing can be missing or different.
  jq -S --slurp --slurpfile before "$KEEPS/before.json" '
    def known($old):
      if type == "object" and ($old | type) == "object" then
        with_entries(.key as $key | select($old | has($key)) | .value |= known($old[$key]))
      elif type == "array" and ($old | type) == "array" then
        [range(length) as $place | .[$place] | known($old[$place])]
      else . end;
    known($before)[]' "$KEEPS/after.json" > "$KEEPS/known.json"
  diff "$KEEPS/before.json" "$KEEPS/known.json"
  sign_in again
  # Opening a device's files needs the same key, and the device's identity.
  owner GET devices | jq -r '.[] | "\(.id) \(.name)"' | while read -r id name; do
    for try in $(seq 1 30); do
      files=$(owner GET "devices/$id/files" 2>&1) && break
      [ "$try" -lt 30 ] || { echo "$name can't be opened: $files"; exit 1; }
      sleep 2
    done
    echo "$name opens, with $(jq '.entries | length' <<< "$files") items"
  done
  echo "Nothing was lost."
  ;;
*) exit 1 ;;
esac

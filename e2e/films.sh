#!/usr/bin/env bash
# Fetches two free films by the Blender Foundation for the pictures in the README,
# CC BY 3.0: www.sintel.org and www.bigbuckbunny.org
set -euo pipefail
cd "$(dirname "$0")/.."

mkdir -p demo/films
is_right() { [ "$(openssl dgst -sha256 -r "$1" 2> /dev/null | cut -d' ' -f1)" = "$2" ]; }
# Blender's own site turns some of GitHub's machines away, so there is a second place.
# That one wants a pause when others have asked for much, so this takes its time.
film() { # film <file> <checksum> <address>...
  local file=demo/films/$1 checksum=$2 address
  shift 2
  is_right "$file" "$checksum" && return
  for address in "$@"; do
    curl -fsSL --retry 12 --retry-delay 40 --retry-max-time 540 --max-time 180 -o "$file" "$address" && is_right "$file" "$checksum" && return
  done
  echo "$file didn't arrive" >&2
  return 1
}
film sintel.mp4 34bbd52a4b89fdf63c8ace50b268da26653a59508288100cd3c23de276db7931 \
  https://download.blender.org/durian/trailer/sintel_trailer-1080p.mp4 https://media.w3.org/2010/05/sintel/trailer_hd.mp4 & sintel=$!
film bunny.mov 67a3abdfd142e6c32a1994960077a5669b59a5745adceac41de8de540736dc9f \
  https://download.blender.org/peach/trailer/trailer_1080p.mov https://web.archive.org/web/2023id_/https://download.blender.org/peach/trailer/trailer_1080p.mov & bunny=$!
wait $sintel
wait $bunny

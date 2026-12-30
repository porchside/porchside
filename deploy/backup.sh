#!/bin/sh
# Saves everything Porchside knows in one file: ./backup.sh [folder]
#
# That is your settings, people, devices and keys, and your private network if
# you have one. Movies and files stay on your devices, so they aren't in it.
# Porchside stands still for a few seconds meanwhile, and then carries on.
set -eu
umask 077

say() { printf '%s\n' "$*"; }
stop() { printf '\n%s\n' "$*" >&2; exit 1; }

case ${1:-} in
"") folder= ;;
/*) folder=$1 ;;
*) folder=$PWD/$1 ;;
esac
cd "$(dirname "$0")"
folder=${folder:-$PWD/backups}

docker info > /dev/null 2>&1 || stop "Docker isn't running, or you aren't allowed to use it. Start it, or run this with sudo."
container=$(docker compose ps -aq porchside)
[ -n "$container" ] || stop "Porchside isn't installed here, so there is nothing to back up."
image=$(docker inspect -f '{{.Image}}' "$container")
project=$(docker inspect -f '{{index .Config.Labels "com.docker.compose.project"}}' "$container")

set --
for name in $(docker compose config --volumes); do
  [ "$name" != headscale-run ] || continue # Only has a socket in it.
  volume=$(docker volume ls -q --filter "label=com.docker.compose.project=$project" --filter "label=com.docker.compose.volume=$name")
  [ -z "$volume" ] || set -- "$@" -v "$volume:/backup/volumes/$name:ro"
done

mkdir -p "$folder"
file=$folder/porchside-$(date +%Y-%m-%d-%H%M%S).tar.gz
helper=
running=
finish() {
  [ -z "$running" ] || docker unpause $running > /dev/null
  [ -z "$helper" ] || docker rm -f "$helper" > /dev/null
  rm -f "$file.part"
}
trap finish EXIT
trap 'exit 1' HUP INT TERM

helper=$(docker create --network none --user 0 --workdir /backup --entrypoint tar "$@" "$image" \
  --create --gzip --numeric-owner --file=- .)
for name in .env compose.override.yaml; do
  [ ! -f "$name" ] || docker cp "$name" "$helper:/backup/$name" > /dev/null 2>&1
done

# Standing still, so that nothing changes while it is being copied.
running=$(docker compose ps -q --status running)
[ -z "$running" ] || docker pause $running > /dev/null
docker start --attach "$helper" > "$file.part"
[ -z "$running" ] || docker unpause $running > /dev/null
running=

tar -tzf "$file.part" | grep -qx './volumes/data/porchside.db' || stop "The backup isn't complete, so it was deleted."
mv "$file.part" "$file"

say "Saved in $file"
say "It has the key to your devices in it. Keep it where only you can open it, and not only on this computer."

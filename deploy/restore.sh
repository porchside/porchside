#!/bin/sh
# Puts back what backup.sh saved, here or on a new computer:
#
#   ./restore.sh backups/porchside-2027-01-31-093000.tar.gz
#
# Everything Porchside has on this computer now is replaced. If you move to a
# new computer, stop the old one first with: docker compose down
set -eu
umask 077

say() { printf '%s\n' "$*"; }
stop() { printf '\n%s\n' "$*" >&2; exit 1; }
saved() { [ -f .env ] && sed -n "s/^$1=//p" .env | tail -1 || true; }

case ${1:-} in
"") stop "Say which backup to put back, such as: ./restore.sh backups/porchside-2027-01-31-093000.tar.gz" ;;
/*) file=$1 ;;
*) file=$PWD/$1 ;;
esac
cd "$(dirname "$0")"

docker info > /dev/null 2>&1 || stop "Docker isn't running, or you aren't allowed to use it. Start it, or run this with sudo."
[ -f "$file" ] || stop "There is no file called $file"
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
trap 'exit 1' HUP INT TERM
# Reads all of it, so a damaged backup is found before anything is replaced.
tar -tzf "$file" > "$work/list" 2> /dev/null || stop "This backup is damaged: $file"
grep -qx './volumes/data/porchside.db' "$work/list" || stop "This isn't a Porchside backup: $file"

if [ -f .env ] || [ -n "$(docker volume ls -q --filter label=com.docker.compose.project=porchside)" ]; then
  printf 'This replaces everything Porchside has on this computer now. Type yes to go on: ' >&2
  read -r answer || answer=""
  [ "$answer" = yes ] || stop "Nothing was changed."
  docker compose down --remove-orphans
fi

for name in .env compose.override.yaml; do
  [ ! -f "$name" ] || mv "$name" "$name.before"
  if grep -qx "./$name" "$work/list"; then
    tar -xzf "$file" -C "$work" "./$name"
    cp "$work/$name" "$name"
  fi
done

say "Getting ready. On a new computer this takes a few minutes."
docker compose up --no-start
container=$(docker compose ps -aq porchside)
image=$(docker inspect -f '{{.Image}}' "$container")
project=$(docker inspect -f '{{index .Config.Labels "com.docker.compose.project"}}' "$container")

set --
for name in $(docker compose config --volumes); do
  [ "$name" != headscale-run ] || continue
  volume=$(docker volume ls -q --filter "label=com.docker.compose.project=$project" --filter "label=com.docker.compose.volume=$name")
  [ -z "$volume" ] || set -- "$@" -v "$volume:/backup/volumes/$name"
done
docker run --rm --interactive --network none --user 0 --workdir /backup --entrypoint sh "$@" "$image" -c \
  'find volumes -mindepth 2 -delete && tar --extract --gzip --numeric-owner --same-permissions --file=- ./volumes' < "$file"

docker compose up -d --wait || stop "Something didn't start. To see why, run: docker compose logs"

domain=$(saved DOMAIN)
port=$(saved PORCHSIDE_PORT)
say ""
if [ -n "$domain" ]; then
  say "Everything is back. Open it at https://$domain"
  say "If this is a new computer, that name and the ports on your router have to point to it now."
else
  say "Everything is back. Open it at http://localhost:${port:-8080}"
fi

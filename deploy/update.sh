#!/bin/sh
# Updates Porchside to the newest version. It makes a backup first, so that you
# can go back.
set -eu
cd "$(dirname "$0")"

say() { printf '%s\n' "$*"; }
stop() { printf '\n%s\n' "$*" >&2; exit 1; }

# The shell reads all of this before it starts, so git may replace this file.
if [ "${1:-}" != downloaded ]; then
  ./backup.sh
  say ""
  say "Getting the newest version."
  git pull --quiet --ff-only || stop "The newest version couldn't be downloaded. Nothing was changed."
  exec ./update.sh downloaded
fi

version=$([ -f .env ] && sed -n 's/^PORCHSIDE_VERSION=//p' .env | tail -1 || true)
[ -z "$version" ] || say "PORCHSIDE_VERSION in .env keeps you at $version. Remove it there to get the newest one."
if ! docker pull --quiet "ghcr.io/porchside/porchside:${version:-latest}" > /dev/null 2>&1; then
  say "There is no ready-made version to download, so it is built here. That can take ten minutes or more."
  docker compose build --pull porchside
fi
docker compose pull --quiet --ignore-buildable
docker compose up -d --wait || stop "Something didn't start. To see why, run: docker compose logs"
say ""
say "Porchside is up to date."

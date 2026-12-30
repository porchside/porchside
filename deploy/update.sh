#!/bin/sh
# Updates Porchside to the newest version. It makes a backup first, so that you
# can go back.
set -eu
cd "$(dirname "$0")"

say() { printf '%s\n' "$*"; }
stop() { printf '\n%s\n' "$*" >&2; exit 1; }

# The shell reads all of this before it starts, so this file may be replaced.
if [ "${1:-}" != downloaded ]; then
  ./backup.sh
  say ""
  say "Getting the newest version."
  if [ -e ../.git ]; then
    git pull --quiet --ff-only || stop "The newest version couldn't be downloaded. Nothing was changed."
  else
    new=$(mktemp -d)
    trap 'rm -rf "$new"' EXIT
    from=${PORCHSIDE_RELEASES:-https://github.com/porchside/porchside/releases/latest/download}
    curl -fsSL "$from/porchside.tar.gz" | tar -xz -C "$new" && [ -x "$new/porchside/update.sh" ] ||
      stop "The newest version couldn't be downloaded. Nothing was changed."
    rm -rf before
    mkdir before
    cp -p ./*.sh compose.yaml compose.headscale.yaml before/
    mv -f "$new"/porchside/* .
    rm -rf "$new"
  fi
  exec ./update.sh downloaded
fi

version=$([ -f .env ] && sed -n 's/^PORCHSIDE_VERSION=//p' .env | tail -1 || true)
[ -z "$version" ] || say "PORCHSIDE_VERSION in .env keeps you at $version. Remove it there to get the newest one."
version=${version:-$(sed -n 's/.*{PORCHSIDE_VERSION:-\(.*\)}.*/\1/p' compose.yaml)}
image=ghcr.io/porchside/porchside:$version
if ! docker pull --quiet "$image" > /dev/null 2>&1 && ! docker image inspect "$image" > /dev/null 2>&1; then
  grep -q '^    build:' compose.yaml || stop "Version $version couldn't be downloaded. The one from before is still running. Try again later."
  say "There is no ready-made version to download, so it is built here. That can take ten minutes or more."
  docker compose build --pull porchside
fi
docker compose pull --quiet --policy missing --ignore-buildable
docker compose up -d --wait || stop "Something didn't start. To see why, run: docker compose logs"
say ""
say "Porchside is up to date, with version $version."

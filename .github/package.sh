#!/bin/sh
# Makes porchside.tar.gz, which has all that a computer needs to run a version
# that is already built: package.sh <file to make>
set -eu
cd "$(dirname "$0")/.."
version=$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml server/Cargo.toml | head -1)
for file in deploy/compose.yaml deploy/compose.headscale.yaml; do
  grep -qF "porchside:\${PORCHSIDE_VERSION:-$version}" "$file" || { echo "$file isn't for version $version" >&2; exit 1; }
done
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
mkdir "$work/porchside"
for file in install.sh update.sh backup.sh restore.sh; do install -m 755 "deploy/$file" "$work/porchside/"; done
for file in compose.yaml compose.headscale.yaml; do
  # The source isn't in there, so it can't be built.
  sed '/^    build: \.\.$/d' "deploy/$file" > "$work/porchside/$file"
  chmod 644 "$work/porchside/$file"
done
install -m 644 LICENSE "$work/porchside/"
tar --create --gzip --owner=0 --group=0 --file="$1" -C "$work" porchside
echo "$version"

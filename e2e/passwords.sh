#!/usr/bin/env bash
# Makes up passwords for this one run at GitHub, which hides them in what it
# shows. The later steps find them in their environment.
set -euo pipefail

keep() { # keep <name> <value>
  echo "::add-mask::$2"
  echo "$1=$2" >> "$GITHUB_ENV"
}
for name in OWNER_PASSWORD DEVICE_PASSWORD PORCHSIDE_SETUP_CODE; do
  keep "$name" "Aa1-$(openssl rand -hex 12)"
done
if [ "$(uname)" = Darwin ]; then
  # A Mac shares its own screen, with the account that is signed in on it.
  echo "SCREEN_NAME=$USER" >> "$GITHUB_ENV"
else
  # VNC only looks at the first eight letters.
  keep SCREEN_PASSWORD "$(openssl rand -hex 4)"
fi

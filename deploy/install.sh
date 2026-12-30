#!/bin/sh
# Sets up Porchside with a few questions. Run it again to change your answers;
# nothing you have added is lost.
set -eu
umask 077
cd "$(dirname "$0")"

say() { printf '%s\n' "$*"; }
stop() { printf '\n%s\n' "$*" >&2; exit 1; }
ask() { # ask <question> <default>
  if [ -n "$2" ]; then printf '%s [%s]: ' "$1" "$2" >&2; else printf '%s: ' "$1" >&2; fi
  read -r answer || answer=""
  printf '%s' "${answer:-$2}"
}
saved() { [ -f .env ] && sed -n "s/^$1=//p" .env | tail -1 || true; }
random() { od -An -N16 -tx1 /dev/urandom | tr -d ' \n'; }

command -v docker > /dev/null || stop "Porchside needs Docker. Install it from https://docs.docker.com/get-started/get-docker/ and run this again."
docker info > /dev/null 2>&1 || stop "Docker isn't running, or you aren't allowed to use it. Start it, or run this with sudo."
version=$(docker compose version --short 2> /dev/null | sed 's/^v//') || true
[ -n "$version" ] || stop "Porchside needs Docker Compose. See https://docs.docker.com/compose/install/"
if [ "$(printf '%s\n2.23.1\n' "$version" | sort -V | head -1)" != "2.23.1" ]; then
  stop "Docker Compose $version is too old. Porchside needs 2.23.1 or newer."
fi

say "Welcome to Porchside."
say ""
say "How will you reach your devices?"
say "  1. Set up a private network for me, so it works from anywhere"
say "  2. They're on my home network, or this computer already uses Headscale or Tailscale"
before=$(saved COMPOSE_FILE)
choice=$(ask "Choose 1 or 2" "$([ "$before" = compose.yaml ] && echo 2 || echo 1)")

code=$(saved PORCHSIDE_SETUP_CODE)
code=${code:-$(random)}
# Made new, because an old one keeps who could read it.
rm -f .env.before
[ ! -f .env ] || cp .env .env.before
new=$(mktemp ./.env.XXXXXX)
trap 'rm -f "$new"' EXIT
# Keep settings that were added by hand.
if [ -f .env ]; then
  grep -vE '^(COMPOSE_FILE|COMPOSE_PROFILES|DOMAIN|DUCKDNS_NAME|DUCKDNS_TOKEN|PORCHSIDE_SETUP_CODE|PORCHSIDE_PORT)=' .env > "$new" || true
fi

case "$choice" in
1)
  say ""
  say "Your devices need a name to find this computer by, such as home.example.com."
  say "If you don't have one, make a free one at https://www.duckdns.org"
  domain=$(ask "Name" "$(saved DOMAIN)")
  domain=$(printf '%s' "$domain" | sed -e 's|^https*://||' -e 's|/.*$||' | tr 'A-Z' 'a-z')
  printf '%s' "$domain" | grep -qE '^[a-z0-9-]+(\.[a-z0-9-]+)+$' || stop "“${domain}” doesn't look like a name such as home.example.com."
  {
    echo "COMPOSE_FILE=compose.headscale.yaml"
    echo "DOMAIN=$domain"
    echo "PORCHSIDE_SETUP_CODE=$code"
  } >> "$new"
  case "$domain" in
  *.duckdns.org)
    say "Copy the token from the top of the page at https://www.duckdns.org"
    token=$(ask "DuckDNS token" "$(saved DUCKDNS_TOKEN)")
    {
      echo "COMPOSE_PROFILES=duckdns"
      echo "DUCKDNS_NAME=${domain%.duckdns.org}"
      echo "DUCKDNS_TOKEN=$token"
    } >> "$new"
    ;;
  esac
  address="https://$domain"
  say "Everyone on the internet can open the sign-in page there, so choose a good password."
  ;;
2)
  port=$(saved PORCHSIDE_PORT)
  port=$(ask "Port to use on this computer" "${port:-8080}")
  {
    echo "COMPOSE_FILE=compose.yaml"
    echo "PORCHSIDE_PORT=$port"
    echo "PORCHSIDE_SETUP_CODE=$code"
  } >> "$new"
  address="http://localhost:$port"
  ;;
*) stop "Please choose 1 or 2." ;;
esac
chmod 600 "$new"
mv "$new" .env

say ""
say "Starting. The first time takes a few minutes."
docker compose up -d --wait || stop "Something didn't start. If it says above that an address is already in use,
another program on this computer uses that port. Otherwise, to see why, run:
docker compose logs"

if [ "$choice" = 1 ]; then
  say "Checking that $address works. Getting a certificate can take a minute."
  tries=0
  until docker compose exec -T caddy wget -q -T 5 -O /dev/null "$address/api/status" 2> /dev/null; do
    tries=$((tries + 1))
    if [ "$tries" -ge 20 ]; then
      say ""
      say "Porchside is running, but $address has no certificate yet. Check that:"
      say "  - $domain points to the public address of this network"
      say "  - your router sends ports 80 and 443 (tcp) and 3478 (udp) to this computer"
      say "Some internet providers don't allow this. A small cloud server works then."
      say "To see what is wrong, run: docker compose logs caddy"
      break
    fi
    sleep 3
  done
fi

say ""
say "Open this to finish:"
say "  $address/#setup=$code"
if [ "$choice" = 2 ]; then
  say ""
  say "Others on your network can open it too, with this computer's address instead of localhost."
  say "Passwords aren't encrypted on the way, so only do that on a network you trust."
fi

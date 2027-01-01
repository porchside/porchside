#!/usr/bin/env bash
# Runs Porchside on a Mac or Linux machine on GitHub, with that machine itself
# as a device and films on it. Needs the passwords from phones.yml.
set -euo pipefail
cd "$(dirname "$0")/.."

# The apps bring their own pages, and show more than the phones' browsers.
FOR_APPS=${FOR_APPS:-}

work=()
begin() { # begin <name> <command…>
  local name=$1
  shift
  "$@" > "$name.log" 2>&1 &
  work+=("$!:$name")
}
npm_ci() (
  cd "$1"
  # GitHub's Macs sometimes lose the connection.
  for _ in 1 2 3; do npm ci --no-audit --no-fund && exit; sleep 5; done
  exit 1
)
if [ "$(uname)" = Darwin ]; then
  export HOMEBREW_NO_AUTO_UPDATE=1
  begin tools brew install --quiet ffmpeg
else
  install() {
    sudo apt-get update
    sudo apt-get install -y --no-install-recommends ffmpeg openssh-server tigervnc-standalone-server tigervnc-tools xterm openbox xinput
  }
  begin tools install
fi
if [ -n "$FOR_APPS" ]; then
  mkdir -p web/dist
  echo '<!doctype html>' > web/dist/index.html
else
  begin e2e npm_ci e2e
  (npm_ci web && cd web && npm run build) > web.log 2>&1 || { tail -40 web.log; exit 1; }
fi
cargo build
for one in "${work[@]}"; do
  wait "${one%%:*}" || { tail -40 "${one#*:}.log"; exit 1; }
done

home=$(bash e2e/add-account.sh "$TEST_USER")
if [ "$(uname)" = Darwin ]; then
  bash e2e/mac-screen.sh
else
  echo "$SCREEN_PASSWORD" | vncpasswd -f | sudo -u "$TEST_USER" tee "$home/.screen" > /dev/null
  sudo -u "$TEST_USER" bash -c "cd $home && chmod 600 .screen && export HOME=$home DISPLAY=:7 &&
    (setsid Xtigervnc :7 -localhost -rfbport 5900 -geometry 1280x800 -SecurityTypes VncAuth -PasswordFile .screen > /tmp/screen.log 2>&1 &) &&
    sleep 3 && (setsid openbox > /dev/null 2>&1 &) && (setsid xinput test-xi2 --root > /tmp/arrived.log 2>&1 &) &&
    sleep 2 && (setsid xterm -maximized -fa Monospace -fs 14 > /dev/null 2>&1 &) &&
    sleep 2 && (setsid xterm -geometry 14x2-20-20 > /dev/null 2>&1 &)"
  # The small window gets the keyboard, so what is typed only goes to the big
  # one after a click on it.
fi

mkdir videos data
sh e2e/make-videos.sh "$PWD/videos"
sudo mkdir -p "$home/Movies" "$home/Pictures" "$home/Notes"
sudo cp -R videos/Movies/. "$home/Movies/"
sudo cp -R videos/Shows "$home/"
echo "Water the tomatoes" | sudo tee "$home/Notes/garden.txt" > /dev/null
sudo chown -R "$TEST_USER" "$home/Movies" "$home/Pictures" "$home/Notes" "$home/Shows"

if [ -n "$FOR_APPS" ] && [ "$(uname)" = Darwin ]; then
  # Small servers need a while until a film that they convert can begin, and
  # Apple's player doesn't like to wait.
  mkdir slow
  printf '#!/bin/sh\ncase "$*" in *libx264*) sleep 10 ;; esac\nexec "%s" "$@"\n' "$(command -v ffmpeg)" > slow/ffmpeg
  chmod +x slow/ffmpeg
  PATH="$PWD/slow:$PATH"
fi
PORCHSIDE_DATA="$PWD/data" PORCHSIDE_LISTEN=127.0.0.1:8080 nohup target/debug/porchside > porchside.log 2>&1 &
for _ in $(seq 60); do curl -fsS "$PORCHSIDE_ADDRESS/api/status" 2> /dev/null && break; sleep 1; done
ask() { # ask <path> <json>
  curl -sS --fail-with-body -b cookies -c cookies -H 'Content-Type: application/json' -d "$2" "$PORCHSIDE_ADDRESS/api/$1"
}
ask setup "$(jq -n '{code: env.PORCHSIDE_SETUP_CODE, name: "Alex", password: env.OWNER_PASSWORD}')" > /dev/null
fingerprint=$(ask devices/probe '{"host": "127.0.0.1", "port": 22}' | jq -r .fingerprint)
for name in Attic Kitchen "Garden shed"; do
  ask devices "$(jq -n --arg fingerprint "$fingerprint" --arg name "$name" \
    '{$name, host: "127.0.0.1", port: 22, username: env.TEST_USER, password: env.DEVICE_PASSWORD, $fingerprint}')" | jq .id
done
ask libraries "$(jq -n --arg path "$home/Movies" '{device_id: 1, $path, name: "Films", kind: "movies"}')" | jq '{name, path}'
[ -z "$FOR_APPS" ] || ask libraries "$(jq -n --arg path "$home/Shows" '{device_id: 1, $path, name: "Shows", kind: "shows"}')" | jq '{name, path}'
curl -fsS -b cookies "$PORCHSIDE_ADDRESS/api/media" | jq -e 'map(select(.episode == null)) | length == 3'

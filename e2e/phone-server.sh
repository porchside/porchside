#!/usr/bin/env bash
# Runs Porchside on a Mac or Linux machine on GitHub, with that machine itself
# as a device and films on it. Needs the passwords from phones.yml.
set -euo pipefail
cd "$(dirname "$0")/.."

(cd web && npm ci --no-audit --no-fund && npm run build) > web.log 2>&1 & web=$!
(cd e2e && npm install --no-audit --no-fund) > e2e.log 2>&1 & e2e=$!
if [ "$(uname)" = Darwin ]; then
  HOMEBREW_NO_AUTO_UPDATE=1 brew install --quiet ffmpeg > ffmpeg.log 2>&1 & ffmpeg=$!
else
  (sudo apt-get update && sudo apt-get install -y --no-install-recommends ffmpeg openssh-server) > ffmpeg.log 2>&1 & ffmpeg=$!
fi
wait $web || { tail -40 web.log; exit 1; }
cargo build
wait $e2e || { tail -40 e2e.log; exit 1; }
wait $ffmpeg || { tail -40 ffmpeg.log; exit 1; }

if [ "$(uname)" = Darwin ]; then
  home=/Users/$TEST_USER
  sudo sysadminctl -addUser "$TEST_USER" -password "$DEVICE_PASSWORD" 2>&1 | grep -v -i password || true
  sudo createhomedir -c -u "$TEST_USER"
  sudo dseditgroup -o edit -a "$TEST_USER" -t user com.apple.access_ssh || true
  sudo launchctl enable system/com.openssh.sshd
  sudo launchctl bootstrap system /System/Library/LaunchDaemons/ssh.plist || true
else
  home=/home/$TEST_USER
  sudo useradd -m -s /bin/bash "$TEST_USER"
  echo "$TEST_USER:$DEVICE_PASSWORD" | sudo chpasswd
  echo "PasswordAuthentication yes" | sudo tee /etc/ssh/sshd_config.d/01-test.conf
  sudo systemctl restart ssh
fi
mkdir videos data
sh e2e/make-videos.sh "$PWD/videos"
sudo mkdir -p "$home/Movies" "$home/Pictures" "$home/Notes"
sudo cp -R videos/Movies/. "$home/Movies/"
echo "Water the tomatoes" | sudo tee "$home/Notes/garden.txt" > /dev/null
sudo chown -R "$TEST_USER" "$home/Movies" "$home/Pictures" "$home/Notes"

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
curl -fsS -b cookies "$PORCHSIDE_ADDRESS/api/media" | jq -e 'map(.title) | length == 3'

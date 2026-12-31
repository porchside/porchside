#!/usr/bin/env bash
# Runs Porchside with made-up devices, photos and films, for the pictures in the
# README. Only for GitHub's machines with Linux or macOS: it adds an account and
# renames them. Needs the passwords from pictures.yml.
set -euo pipefail
cd "$(dirname "$0")/.."

# The film and the second. All of both films is in the folder demo/frames.
SINTEL_POSTER=sintel:27.5
SINTEL_START=23.5
BUNNY_POSTER=bunny:10
SUMMER="bunny:5 bunny:9.7 sintel:37 bunny:13.7 bunny:22.4 sintel:24.6 bunny:25 sintel:29.5 bunny:16 sintel:39 bunny:20.4 sintel:26.4 bunny:26 bunny:21.5"
WINTER="sintel:4.4 sintel:6.5 sintel:7.5 sintel:17.5"

# The apps bring their own pages.
FOR_APPS=${FOR_APPS:-}
if [ "$(uname)" = Darwin ]; then
  tools() { HOMEBREW_NO_AUTO_UPDATE=1 brew install --quiet ffmpeg htop; }
else
  tools() {
    sudo apt-get update && sudo apt-get install -y --no-install-recommends ffmpeg openssh-server sqlite3 htop xvfb xauth \
      tigervnc-standalone-server tigervnc-tools dbus-x11 xfce4-panel xfwm4 xfce4-settings feh thunar tumbler mousepad \
      adwaita-icon-theme greybird-gtk-theme fonts-inter
  }
fi
pages() {
  mkdir -p web/dist
  if [ -n "$FOR_APPS" ]; then
    echo '<!doctype html>' > web/dist/index.html
  else
    cd web && npm ci --no-audit --no-fund && npm run build
  fi
}
tests() { [ -n "$FOR_APPS" ] || { cd e2e && npm ci --no-audit --no-fund; }; }
(pages) > web.log 2>&1 & web=$!
(tests) > e2e.log 2>&1 & e2e=$!
tools > tools.log 2>&1 & tools=$!
# Two free films by the Blender Foundation, CC BY 3.0: www.sintel.org and www.bigbuckbunny.org
mkdir -p demo/frames
# Blender's own site turns some of GitHub's machines away, so there is a second place.
film() { # film <file> <checksum> <address>...
  local file=$1 checksum=$2 address
  shift 2
  for address in "$@"; do
    curl -fsSL --retry 3 --max-time 180 -o "$file" "$address" &&
      [ "$(openssl dgst -sha256 -r "$file" | cut -d' ' -f1)" = "$checksum" ] && return
  done
  return 1
}
film demo/sintel.mp4 34bbd52a4b89fdf63c8ace50b268da26653a59508288100cd3c23de276db7931 \
  https://download.blender.org/durian/trailer/sintel_trailer-1080p.mp4 https://media.w3.org/2010/05/sintel/trailer_hd.mp4 & sintel=$!
film demo/bunny.mov 67a3abdfd142e6c32a1994960077a5669b59a5745adceac41de8de540736dc9f \
  https://download.blender.org/peach/trailer/trailer_1080p.mov https://web.archive.org/web/2023id_/https://download.blender.org/peach/trailer/trailer_1080p.mov & bunny=$!
wait $web || { tail -40 web.log; exit 1; }
cargo build
wait $e2e || { tail -40 e2e.log; exit 1; }
wait $tools || { tail -40 tools.log; exit 1; }
wait $sintel
wait $bunny

# What is on the made-up devices.
home=$PWD/demo/home
mkdir -p "$home"/{Documents,Movies,Music,Photos/Summer,Photos/Winter,Projects,Shows}
clip() { ffmpeg -nostdin -loglevel error -y "$@"; }
clip -i demo/sintel.mp4 -c copy -movflags +faststart "$home/Movies/Sintel (2010).mp4"
clip -i demo/bunny.mov -map 0:v:0 -map 0:a:0 -c:v copy -c:a aac -movflags +faststart "$home/Movies/Big Buck Bunny (2008).mp4"
cat > "$home/Movies/Sintel (2010).srt" <<'TEXT'
1
00:00:00,000 --> 00:00:52,000
Subtitles come from the .srt file next to the film.
TEXT
frame() { # frame <film>:<second> <file> [filter]
  case $1 in
    sintel:*) film=demo/sintel.mp4 cut=crop=iw:816 ;; # without the black bars
    *) film=demo/bunny.mov cut=null ;;
  esac
  clip -ss "${1#*:}" -i $film -frames:v 1 -update 1 -vf "$cut,${3:-scale=1600:-2}" -q:v 3 "$2"
}
frame "$SINTEL_POSTER" "$home/Movies/Sintel (2010).jpg" "crop=ih*2/3:ih,scale=600:900"
frame "$BUNNY_POSTER" "$home/Movies/Big Buck Bunny (2008).jpg" "crop=ih*2/3:ih,scale=600:900"
number=2041
for moment in $SUMMER; do frame "$moment" "$home/Photos/Summer/IMG_$((number++)).jpg"; done
for moment in $WINTER; do frame "$moment" "$home/Photos/Winter/IMG_$((number++)).jpg"; done
# All of both films at a glance, to choose from.
[ -n "$FOR_APPS" ] || for film in sintel.mp4 bunny.mov; do
  clip -i "demo/$film" -vf "fps=1,scale=240:-2,drawtext=text='%{pts\:flt}':fontcolor=white:box=1:boxcolor=black:fontsize=20,tile=8x8" -frames:v 1 "demo/frames/${film%.*}.jpg"
done

clip -f lavfi -i color=0x23433a:s=640x360:r=24:d=90 -c:v libx264 -preset ultrafast demo/plain.mp4
for title in "A Field in June (2008)" "Harbour Lights (2017)" "Night Garden (2019)" "Old Reel (1987)" "Paper Lanterns (2021)" \
  "Salt and Cedar (2015)" "Seven Quiet Winters (2003)" "Slow Train North (1994)"; do
  cp demo/plain.mp4 "$home/Movies/$title.mp4"
done
for show in "The Long Porch" "Tidewater"; do
  mkdir -p "$home/Shows/$show/Season 1"
  for episode in 01 02 03; do cp demo/plain.mp4 "$home/Shows/$show/Season 1/$show S01E$episode.mp4"; done
done
echo "Water the tomatoes, and ask Sam about the ladder." > "$home/Documents/Garden plan.txt"
echo "# Shopping" > "$home/Shopping list.md"
touch "$home/.hushlogin"
mkdir -p "$home/.config/htop"
printf '%s\n' hide_userland_threads=1 show_program_path=0 > "$home/.config/htop/htoprc"

# This machine plays all of the devices.
sudo hostname attic
echo "127.0.0.1 attic" | sudo tee -a /etc/hosts > /dev/null
maya=$(bash e2e/add-account.sh maya)
# New accounts there begin with the settings of many tools.
sudo find "$maya" -mindepth 1 -maxdepth 1 -name '.*' -exec rm -rf {} +
sudo cp -R "$home/." "$maya/"
if [ "$(uname)" = Darwin ]; then
  # shellcheck disable=SC2016
  echo 'PS1="%F{green}%n@attic%f:%F{blue}%~%f$ "; alias ls="ls -G"; PATH="/opt/homebrew/bin:$PATH"' | sudo tee "$maya/.zshrc" > /dev/null
  bash e2e/mac-screen.sh
else
  # shellcheck disable=SC2016
  echo 'PS1="\[\e[32m\]\u@\h\[\e[0m\]:\[\e[34m\]\w\[\e[0m\]\$ "; alias ls="ls --color=auto"' | sudo tee /etc/profile.d/demo.sh > /dev/null
  # A small desktop, with one of the photos on it.
  echo "$SCREEN_PASSWORD" | vncpasswd -f | sudo tee "$maya/.screen" > /dev/null
  sudo cp e2e/desktop.sh "$maya/.desktop.sh"
fi
sudo chown -R maya "$maya"
[ "$(uname)" = Darwin ] || sudo -u maya -H bash "$maya/.desktop.sh"

mkdir data
start() {
  PORCHSIDE_DATA="$PWD/data" PORCHSIDE_LISTEN=127.0.0.1:8080 nohup target/debug/porchside >> porchside.log 2>&1 &
  server=$!
  for _ in $(seq 60); do curl -fsS "$PORCHSIDE_ADDRESS/api/status" 2> /dev/null && break; sleep 1; done
}
ask() { # ask <path> <json> [method]
  curl -sS --fail-with-body -b cookies -c cookies -X "${3:-POST}" -H 'Content-Type: application/json' -d "$2" "$PORCHSIDE_ADDRESS/api/$1"
}
start
ask setup "$(jq -n '{code: env.PORCHSIDE_SETUP_CODE, name: "Maya", password: env.OWNER_PASSWORD}')" > /dev/null
fingerprint=$(ask devices/probe '{"host": "127.0.0.1", "port": 22}' | jq -r .fingerprint)
add() { # add <name> <icon> <group>
  ask devices "$(jq -n --arg fingerprint "$fingerprint" --arg name "$1" --arg icon "$2" --arg group "$3" \
    '{$name, $icon, $group, host: "127.0.0.1", port: 22, username: "maya", password: env.DEVICE_PASSWORD, $fingerprint}')" | jq .id
}
add "Attic server" server Home
add "Maya's laptop" laptop Home
add "Studio PC" desktop Home
add "Living room" mini Home
add "Garden server" mini "Summer house"
add "Workshop PC" desktop "Summer house"
ask libraries "$(jq -n --arg path "$maya/Movies" '{device_id: 1, $path, name: "Movies", kind: "movies"}')" | jq .name
ask libraries "$(jq -n --arg path "$maya/Shows" '{device_id: 1, $path, name: "Shows", kind: "shows"}')" | jq .name
share() { # share <name> <access to the first device>
  id=$(ask users "$(jq -n --arg name "$1" '{$name, password: env.OWNER_PASSWORD}')" | jq .id)
  ask "devices/1/access/$id" "$2" PUT > /dev/null
}
share Robin '{"files": "write", "terminal": true, "screen": true, "folder": ""}'
share Sam "$(jq -n --arg folder "$maya/Photos" '{files: "read", terminal: false, screen: false, $folder}')"
progress() { # progress <title> <episode or null> <position> <duration>
  id=$(curl -fsS -b cookies "$PORCHSIDE_ADDRESS/api/media" | jq --arg title "$1" --argjson episode "$2" 'map(select(.title == $title and .episode == $episode))[0].id')
  ask "media/$id/progress" "{\"position\": $3, \"duration\": $4}" PUT
}
progress "The Long Porch" 2 41 90
progress "Slow Train North" null 60 90
progress "Sintel" null "$SINTEL_START" 52

# Some of them pretend to be other systems, and one is off.
kill $server
wait $server || true
sqlite3 data/*.db "UPDATE devices SET os = 'macos' WHERE name = 'Maya''s laptop';
  UPDATE devices SET os = 'windows' WHERE name LIKE '% PC';
  UPDATE devices SET port = 9 WHERE name = 'Workshop PC';"
start
curl -fsS -b cookies "$PORCHSIDE_ADDRESS/api/devices" | jq -c 'map([.name, .os, .online])'

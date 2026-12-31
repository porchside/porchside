#!/bin/bash
# Draws the icons of the apps, from what is written here. Run it on Linux after
# changing something:
#
#     sudo apt-get install librsvg2-bin
#     cp apps/apple/Porchside/heading.ttf ~/.fonts/ && fc-cache
#     apps/art/render.sh
set -euo pipefail
cd "$(dirname "$0")/.."

# The house from the website, in a square of 64.
house() { # house <colour of the walls> <colour of the lamp>
  echo "<path d='M12 30 32 14l20 16M18 34v16M46 34v16M12 50h40' fill='none' stroke='$1' stroke-width='5' stroke-linecap='round' stroke-linejoin='round'/><circle cx='32' cy='34' r='6' fill='$2'/>"
}
evening="<defs><linearGradient id='sky' x1='0' y1='0' x2='0' y2='1'><stop offset='0' stop-color='#23705d'/><stop offset='1' stop-color='#113f34'/></linearGradient><radialGradient id='glow'><stop offset='0' stop-color='#ffc04d' stop-opacity='.42'/><stop offset='1' stop-color='#ffc04d' stop-opacity='0'/></radialGradient></defs>"
draw() { # draw <width> <height> <file> <the size of the picture's own numbers> <what is on it>
  mkdir -p "$(dirname "$3")"
  echo "<svg xmlns='http://www.w3.org/2000/svg' viewBox='0 0 $4'>$5</svg>" | rsvg-convert -w "$1" -h "$2" -o "$3"
}
json() { # json <folder> <content>
  mkdir -p "$1"
  echo "{ $2${2:+, }\"info\": { \"author\": \"xcode\", \"version\": 1 } }" > "$1/Contents.json"
}

# iPhone and iPad.
assets=apple/Porchside/Assets.xcassets
icon=$assets/AppIcon.appiconset
glow="<circle cx='32' cy='34' r='26' fill='url(#glow)'/>"
draw 1024 1024 $icon/light.png "64 64" "$evening<rect width='64' height='64' fill='url(#sky)'/>$glow$(house '#fbfcfa' '#ffc04d')"
draw 1024 1024 $icon/dark.png "64 64" "$evening$glow$(house '#7fd1b5' '#ffc04d')"
draw 1024 1024 $icon/tinted.png "64 64" "<rect width='64' height='64'/>$(house '#d0d0d0' '#ffffff')"
one() { echo "{ $1\"filename\": \"$2.png\", \"idiom\": \"universal\", \"platform\": \"ios\", \"size\": \"1024x1024\" }"; }
look() { echo "\"appearances\": [{ \"appearance\": \"luminosity\", \"value\": \"$1\" }], "; }
json $icon "\"images\": [$(one '' light), $(one "$(look dark)" dark), $(one "$(look tinted)" tinted)]"

# Apple TV, where the icon has layers that move against each other.
tv="$assets/TV Icon.brandassets"
json "$tv" '"assets": [
  { "filename": "Store.imagestack", "idiom": "tv", "role": "primary-app-icon", "size": "1280x768" },
  { "filename": "Icon.imagestack", "idiom": "tv", "role": "primary-app-icon", "size": "400x240" },
  { "filename": "Wide.imageset", "idiom": "tv", "role": "top-shelf-image-wide", "size": "2320x720" },
  { "filename": "Shelf.imageset", "idiom": "tv", "role": "top-shelf-image", "size": "1920x720" }]'
both='"images": [{ "filename": "1.png", "idiom": "tv", "scale": "1x" }, { "filename": "2.png", "idiom": "tv", "scale": "2x" }]'
back="$evening<rect width='400' height='240' fill='url(#sky)'/><circle cx='200' cy='126' r='110' fill='url(#glow)'/>"
front="<g transform='translate(104 22) scale(3)'>$(house '#fbfcfa' '#ffc04d')</g>"
for stack in Icon Store; do
  json "$tv/$stack.imagestack" '"layers": [{ "filename": "Front.imagestacklayer" }, { "filename": "Back.imagestacklayer" }]'
  for layer in Front Back; do
    folder="$tv/$stack.imagestack/$layer.imagestacklayer"
    json "$folder" ""
    [ $layer = Front ] && picture=$front || picture=$back
    if [ $stack = Store ]; then
      json "$folder/Content.imageset" '"images": [{ "filename": "1.png", "idiom": "tv" }]'
      draw 1280 768 "$folder/Content.imageset/1.png" "400 240" "$picture"
    else
      json "$folder/Content.imageset" "$both"
      draw 400 240 "$folder/Content.imageset/1.png" "400 240" "$picture"
      draw 800 480 "$folder/Content.imageset/2.png" "400 240" "$picture"
    fi
  done
done
shelf() { # shelf <name> <width>
  local middle=$(($2 / 2))
  local picture="$evening<rect width='$2' height='720' fill='#0f1715'/><ellipse cx='$middle' cy='330' rx='900' ry='420' fill='url(#glow)'/>
    <g transform='translate($((middle - 512)) 200) scale(5)'>$(house '#7fd1b5' '#ffc04d')</g>
    <text x='$((middle - 160))' y='405' font-family='Bricolage Grotesque' font-weight='700' font-size='150' letter-spacing='-4' fill='#e8eeea'>Porchside</text>"
  json "$tv/$1.imageset" "$both"
  draw "$2" 720 "$tv/$1.imageset/1.png" "$2 720" "$picture"
  draw $(($2 * 2)) 1440 "$tv/$1.imageset/2.png" "$2 720" "$picture"
}
shelf Shelf 1920
shelf Wide 2320

# Android TV. The other icons of the Android app are drawings themselves.
draw 640 360 android/app/src/main/res/drawable-xhdpi/banner.png "320 180" "$evening<rect width='320' height='180' fill='url(#sky)'/>
  <circle cx='76' cy='94' r='90' fill='url(#glow)'/><g transform='translate(28 40) scale(1.5)'>$(house '#fbfcfa' '#ffc04d')</g>
  <text x='134' y='103' font-family='Bricolage Grotesque' font-weight='700' font-size='37' letter-spacing='-1' fill='#fbfcfa'>Porchside</text>"

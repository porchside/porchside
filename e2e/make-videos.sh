#!/bin/sh
# Makes the films for the tests: make-videos.sh <folder>
#
# Each is a minute long. A white line moves from left to right, so a test can
# see which moment is really on the screen, and the subtitles say which moment
# they belong to.
set -eu
cd "$1"
mkdir -p Movies "Shows/The Long Porch/Season 1"

film() { # film <file> <from colour> <to colour> <codec settings…>
  file=$1 from=$2 to=$3
  shift 3
  ffmpeg -nostdin -loglevel error -y \
    -f lavfi -i "gradients=s=640x360:r=24:d=60:n=2:c0=$from:c1=$to:x0=0:y0=0:x1=640:y1=360:speed=0.00001" \
    -f lavfi -i "color=c=white:s=8x360:r=24:d=60" \
    -f lavfi -i "sine=frequency=330:duration=60" \
    -filter_complex "[0][1]overlay=x='(W-w)*t/60':y=0:shortest=1,format=yuv420p[v]" \
    -map "[v]" -map 2:a "$@" "$file"
}
subtitles() { # subtitles <file> [words]
  awk -v words="${2:-This is second}" 'BEGIN { for (n = 0; n < 120; n++) {
    s = n / 2; e = s + 0.5
    printf "%d\r\n00:%02d:%02d,%03d --> 00:%02d:%02d,%03d\r\n%s %.1f\r\n\r\n",
      n + 1, s / 60, int(s) % 60, (s - int(s)) * 1000, e / 60, int(e) % 60, (e - int(e)) * 1000, words, s
  } }' > "$1"
}

film "Movies/Paper Lanterns (2021).mp4" 0x7a2f1d 0xe8a24a -c:v libx264 -preset veryfast -c:a aac -movflags +faststart &
film "Movies/Night Garden (2019).mkv" 0x12253f 0x3f8f7a -c:v libx264 -preset veryfast -c:a ac3 &
film "Movies/Old Reel (1987).avi" 0x3b3226 0xb8a47a -c:v mpeg4 -q:v 5 -c:a libmp3lame &
film "Shows/The Long Porch/Season 1/The Long Porch S01E01.mp4" 0x21432f 0x9fc37b -c:v libx264 -preset veryfast -c:a aac &
film "Shows/The Long Porch/Season 1/The Long Porch S01E02.mp4" 0x402a4f 0xd98aa0 -c:v libx264 -preset veryfast -c:a aac &
wait

# Puts German and English subtitles inside a film as well.
subtitles german.srt "Im Film, second"
subtitles english.srt "In the film, second"
inside() { # inside <file> <kind of subtitles> [option...]
  new="${1%.*}.new.${1##*.}"
  file=$1 kind=$2
  shift 2
  ffmpeg -nostdin -loglevel error -y -i "$file" -i german.srt -i english.srt -map 0 -map 1 -map 2 -c copy -c:s "$kind" \
    -metadata:s:s:0 language=ger -metadata:s:s:1 language=eng -metadata:s:s:1 title=Full "$@" "$new"
  mv "$new" "$file"
}
inside "Movies/Paper Lanterns (2021).mp4" mov_text -movflags +faststart
inside "Movies/Night Garden (2019).mkv" subrip
inside "Shows/The Long Porch/Season 1/The Long Porch S01E01.mp4" mov_text
rm german.srt english.srt

subtitles "Movies/Paper Lanterns (2021).en.srt"
subtitles "Movies/Night Garden (2019).srt"
subtitles "Movies/Old Reel (1987).srt"
ls -lR .

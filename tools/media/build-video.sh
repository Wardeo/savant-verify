#!/usr/bin/env bash
# Build the narrated demo video from the recorded clips.
#   tools/media/build-video.sh MEDIA_DIR
# Voice-over: macOS `say` (run on the host). Editing: ffmpeg in savant-verify-e2e.
set -euo pipefail
ROOT="$(cd "$(dirname "$0")/../.." && pwd)"
MEDIA="$(cd "$1" && pwd)"
WORK="$MEDIA/build"
mkdir -p "$WORK"
VOICE="${VOICE:-Samantha}"

grep -v '^#' "$ROOT/tools/media/narration.txt" | while IFS='|' read -r id clip caption text; do
  [ -n "$id" ] || continue
  say -v "$VOICE" -r 178 -o "$WORK/voice-$id.aiff" "$text"
  printf '%s' "$caption" > "$WORK/caption-$id.txt"
done

printf 'AI agents say they are done.\n\nAre they?' > "$WORK/card-00.txt"
printf 'savant-verify' > "$WORK/card-06a.txt"
printf 'Savant reads. Code has the last word.' > "$WORK/card-06b.txt"
printf 'github.com/Wardeo/savant-verify   #BuiltWithSavant' > "$WORK/card-06c.txt"

docker run --rm -v "$MEDIA":/m -v "$ROOT/tools/media/narration.txt":/n.txt:ro savant-verify-e2e bash -c '
set -euo pipefail
cd /m/build
FONT=/usr/share/fonts/truetype/dejavu/DejaVuSans.ttf
BOLD=/usr/share/fonts/truetype/dejavu/DejaVuSans-Bold.ttf
dur() { ffprobe -v error -show_entries format=duration -of csv=p=0 "$1"; }
calc() { awk "BEGIN { printf \"%.3f\", $1 }"; }
: > list.txt
grep -v "^#" /n.txt | while IFS="|" read -r id clip caption text; do
  [ -n "$id" ] || continue
  nd=$(dur voice-$id.aiff)
  if [ "$clip" = CARD ]; then
    D=$(calc "$nd + 1.4")
    if [ "$id" = 00 ]; then
      vf="drawtext=fontfile=$BOLD:textfile=card-00.txt:fontcolor=white:fontsize=84:line_spacing=18:x=(w-text_w)/2:y=(h-text_h)/2"
    else
      vf="drawtext=fontfile=$BOLD:textfile=card-06a.txt:fontcolor=white:fontsize=110:x=(w-text_w)/2:y=h/2-190,drawtext=fontfile=$FONT:textfile=card-06b.txt:fontcolor=0xf5c542:fontsize=56:x=(w-text_w)/2:y=h/2-10,drawtext=fontfile=$FONT:textfile=card-06c.txt:fontcolor=0xbbbbbb:fontsize=40:x=(w-text_w)/2:y=h/2+110"
    fi
    ffmpeg -nostdin -loglevel error -y -f lavfi -i "color=c=0x14171c:s=1920x1080:r=30:d=$D" -i voice-$id.aiff \
      -filter_complex "[0:v]$vf,fade=t=in:st=0:d=0.4,fade=t=out:st=$(calc "$D - 0.4"):d=0.4[v];[1:a]adelay=500|500,apad,atrim=duration=$D,aresample=48000[a]" \
      -map "[v]" -map "[a]" -c:v libx264 -preset medium -crf 20 -pix_fmt yuv420p -c:a aac -b:a 160k -ar 48000 seg-$id.mp4
  else
    cd_=$(dur /m/$clip)
    D=$(calc "($cd_ > $nd + 1.0) ? $cd_ : $nd + 1.0")
    ffmpeg -nostdin -loglevel error -y -i /m/$clip -i voice-$id.aiff -filter_complex "\
[0:v]scale=1920:1080:force_original_aspect_ratio=decrease,pad=1920:1080:(ow-iw)/2:(oh-ih)/2,fps=30,\
tpad=stop_mode=clone:stop_duration=60,trim=duration=$D,setpts=PTS-STARTPTS,\
drawbox=y=ih-104:w=iw:h=104:color=black@0.78:t=fill,\
drawtext=fontfile=$BOLD:textfile=caption-$id.txt:fontcolor=white:fontsize=40:x=60:y=h-72,\
fade=t=in:st=0:d=0.3,fade=t=out:st=$(calc "$D - 0.3"):d=0.3[v];\
[1:a]adelay=300|300,apad,atrim=duration=$D,aresample=48000[a]" \
      -map "[v]" -map "[a]" -c:v libx264 -preset medium -crf 20 -pix_fmt yuv420p -c:a aac -b:a 160k -ar 48000 seg-$id.mp4
  fi
  echo "file seg-$id.mp4" >> list.txt
  echo "segment $id: $(dur seg-$id.mp4)s"
done
ffmpeg -nostdin -loglevel error -y -f concat -safe 0 -i list.txt -c copy -movflags +faststart /m/savant-verify-demo.mp4
echo "total: $(dur /m/savant-verify-demo.mp4)s"
'

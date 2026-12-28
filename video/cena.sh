# Records one scene: cena.sh <name>
N=$1; T0=$(python3 -c 'import time;print(time.time())')
ffmpeg -nostdin -hide_banner -loglevel error -y -f avfoundation -thread_queue_size 1024 -framerate 30 -capture_cursor 1 -i "0:BlackHole 2ch" -c:v libx264 -preset ultrafast -crf 13 -pix_fmt yuv420p -c:a aac -b:a 192k "out/$N.mov" 2> "out/$N.ffmpeg.txt" &
P=$!; sleep 2; /tmp/mao "video/$N.txt" out "$T0" | tee "out/$N.log"; R=${PIPESTATUS[0]}; sleep 1
kill -INT $P; wait $P; cat "out/$N.ffmpeg.txt" | tail -3; screencapture -x -m "out/$N-fim.png"; exit $R

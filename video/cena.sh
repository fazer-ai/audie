# Records one scene: cena.sh <name>
N=$1; /tmp/grava "out/$N.mov" > "out/$N.rec.txt" 2>&1 & P=$!
for i in $(seq 20); do [ -f "out/$N.mov.t0" ] && break; sleep 0.5; done; sleep 1.5
EV="out/$N.ev" STRICT=1 /tmp/mao "video/$N.txt" out "$(date +%s)" | tee "out/$N.log"; R=${PIPESTATUS[0]}; sleep 2
kill -INT $P; wait $P; cat "out/$N.rec.txt"; ffmpeg -nostdin -v error -y -i "out/$N.mov" -f f32le -ar 48000 -ac 2 -i "out/$N.mov.f32" -map 0:v -map 1:a -c:v copy -c:a pcm_s16le out/tmp.mov && mv out/tmp.mov "out/$N.mov" && rm "out/$N.mov.f32"; screencapture -x -m "out/$N-fim.png"; exit $R

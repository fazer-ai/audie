# Records one scene: cena.sh <name>
N=$1; /tmp/grava "out/$N.mov" > "out/$N.rec.txt" 2>&1 & P=$!
for i in $(seq 20); do [ -f "out/$N.mov.t0" ] && break; sleep 0.5; done; sleep 1.5
EV="out/$N.ev" STRICT=1 /tmp/mao "video/$N.txt" out "$(date +%s)" | tee "out/$N.log"; R=${PIPESTATUS[0]}; sleep 2
kill -INT $P; wait $P; cat "out/$N.rec.txt"; screencapture -x -m "out/$N-fim.png"; exit $R

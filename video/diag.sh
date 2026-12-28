sips -g pixelWidth /dev/null >/dev/null 2>&1; i=0
for u in https://example.com https://fazer.ai/audie/download; do i=$((i+1)); open -a Safari "$u"; sleep 15; screencapture -x -m out/safari-$i.png; done
osascript -e 'tell application "Safari" to get name of front document' > out/diag.log 2>&1 & sleep 5
log show --last 1m --predicate 'process CONTAINS "WebKit" AND messageType >= 16' --style compact 2>/dev/null | tail -30 >> out/diag.log
(/Applications/Google\ Chrome.app/Contents/MacOS/Google\ Chrome --no-first-run --no-default-browser-check --lang=pt-BR "https://fazer.ai/audie/download" >/dev/null 2>&1 &); sleep 15; screencapture -x -m out/chrome.png; pkill -x "Google Chrome"; exit 0

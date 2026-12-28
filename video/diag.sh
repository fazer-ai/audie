i=0; for u in https://example.com https://fazer.ai/audie https://fazer.ai/audie/download; do i=$((i+1)); open -a Safari "$u"; sleep 14; screencapture -x -m out/safari-$i.png; done
osascript -e 'tell application "Safari" to quit'
open -a "Google Chrome" --args --no-first-run --no-default-browser-check --lang=pt-BR "https://fazer.ai/audie/download"; sleep 15; screencapture -x -m out/chrome.png

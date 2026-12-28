pkill -x CoreServicesUIAgent; sleep 1
(/Applications/Google\ Chrome.app/Contents/MacOS/Google\ Chrome --no-first-run --no-default-browser-check --lang=pt-BR --window-position=90,40 --window-size=1100,660 "https://fazer.ai/audie" >/dev/null 2>&1 &); sleep 14
/tmp/mao video/cookies.txt out $(date +%s); bash video/cena.sh instalar; ls -la ~/Downloads /Volumes /Applications | grep -iE "audie|volumes"; pkill -x "Google Chrome"; exit 0

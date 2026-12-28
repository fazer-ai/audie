open -a Safari "https://fazer.ai"; sleep 12
osascript -e 'tell application "System Events" to tell process "Safari" to set position of window 1 to {90, 40}' -e 'tell application "System Events" to tell process "Safari" to set size of window 1 to {1100, 660}'
sleep 2; bash video/cena.sh instalar; ls -la ~/Downloads /Volumes /Applications | grep -iE "audie|volumes"

[ -f video/fala1.wav ] || { say -v Luciana -r 160 -o /tmp/a.aiff "Amanhã, às nove, eu passo aí, e levo o pão de queijo."; afconvert -f WAVE -d LEI16 /tmp/a.aiff video/fala1.wav; }
gh release download v0.6.0 -R fazer-ai/audie -p '*aarch64.dmg' -D /tmp/dmgs; hdiutil attach -quiet -nobrowse -mountpoint /tmp/dmg /tmp/dmgs/*.dmg
cp -R /tmp/dmg/*.app /Applications/; hdiutil detach -quiet /tmp/dmg; open "$(ls -d /Applications/*audie*.app)"; sleep 8
open "x-apple.systempreferences:com.apple.preference.security?Privacy_Accessibility"; sleep 7
osascript -e 'tell application "System Events" to tell process "System Settings" to set position of window 1 to {24, 44}'; sleep 1; pkill -x "System Settings"; sleep 1
sudo dscl . -create /Users/runner RealName "Marina"; sudo sysadminctl -addUser marina -fullName "Marina Teste" -password santa -admin 2>&1 | tail -1; dscl . -authonly marina santa && echo ok
bash video/cena.sh passos
tail -15 ~/Library/Logs/ai.fazer.reader/*.log

gh release download v0.6.0 -R fazer-ai/audie -p '*aarch64.dmg' -D /tmp/dmgs; hdiutil attach -quiet -nobrowse -mountpoint /tmp/dmg /tmp/dmgs/*.dmg
cp -R /tmp/dmg/*.app /Applications/; hdiutil detach -quiet /tmp/dmg; open "$(ls -d /Applications/*audie*.app)"; sleep 8
open "x-apple.systempreferences:com.apple.preference.security?Privacy_Accessibility"; sleep 7
osascript -e 'tell application "System Events" to tell process "System Settings" to set position of window 1 to {24, 44}'; sleep 1; pkill -x "System Settings"; sleep 1
sudo dscl . -create /Users/runner RealName "Marina Souza"
sudo dscl . -passwd /Users/runner santa || sudo sysadminctl -resetPasswordFor runner -newPassword santa
if dscl . -authonly runner santa; then echo "own password"; python3 -c "
t=open('video/passos.txt').read(); a=t.index('mark|usuario (cortar)'); b=t.index('mark|senha'); open('video/passos.txt','w').write(t[:a]+t[b:])"
else echo "second admin"; sudo sysadminctl -addUser marina -fullName "Outra Conta" -password santa -admin 2>&1 | tail -1; dscl . -authonly marina santa && echo ok; fi
bash video/cena.sh passos
tail -15 ~/Library/Logs/ai.fazer.reader/*.log

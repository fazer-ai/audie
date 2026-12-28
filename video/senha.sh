gh release download v0.6.0 -R fazer-ai/audie -p '*aarch64.dmg' -D /tmp/dmgs; hdiutil attach -quiet -nobrowse -mountpoint /tmp/dmg /tmp/dmgs/*.dmg
cp -R /tmp/dmg/*.app /Applications/; hdiutil detach -quiet /tmp/dmg; open "$(ls -d /Applications/*audie*.app)"; sleep 8
say -v Luciana -r 160 -o /tmp/frase.aiff "Amanhã, às nove, eu passo aí, e levo o pão de queijo."
open "x-apple.systempreferences:com.apple.preference.security?Privacy_Accessibility"; sleep 7
osascript -e 'tell application "System Events" to tell process "System Settings" to set position of window 1 to {24, 44}'; sleep 1; pkill -x "System Settings"; sleep 1
sudo sysadminctl -addUser marina -fullName "Marina Teste" -password santa -admin 2>&1 | tail -2; dscl . -authonly marina santa && echo ok; id marina
bash video/cena.sh senha
tail -15 ~/Library/Logs/ai.fazer.reader/*.log
sudo log show --last 90s --style compact --predicate 'process == "authd" OR process == "SecurityAgent" OR process CONTAINS "SecurityPrivacyExtension" OR process == "opendirectoryd" OR process == "tccd"' > out/auth.log 2>&1; wc -l out/auth.log

gh release download v0.6.0 -R fazer-ai/audie -p '*aarch64.dmg' -D /tmp/dmgs; hdiutil attach -quiet -nobrowse -mountpoint /tmp/dmg /tmp/dmgs/*.dmg
cp -R /tmp/dmg/*.app /Applications/; hdiutil detach -quiet /tmp/dmg
G="insert or replace into access (service,client,client_type,auth_value,auth_reason,auth_version) values"
sudo sqlite3 "/Library/Application Support/com.apple.TCC/TCC.db" "$G ('kTCCServiceAccessibility','ai.fazer.reader',0,2,3,1);"
sqlite3 "$HOME/Library/Application Support/com.apple.TCC/TCC.db" "$G ('kTCCServiceMicrophone','ai.fazer.reader',0,2,3,1);"
C="$HOME/Library/Application Support/ai.fazer.reader"; mkdir -p "$C"; echo '{"version":1,"language":"pt-BR","onboarding":{"step":"downloads","reading":true,"dictation":true}}' > "$C/settings.json"
say -v '?' | grep -i pt_; say -v Luciana -r 175 -o /tmp/fala.aiff "Combinado! Eu leio o roteiro hoje à noite e respondo amanhã cedo."
open "$(ls -d /Applications/*audie*.app)"; sleep 8
/tmp/mao video/baixar.txt out $(date +%s)
cat > /tmp/r.html <<'H'
<html><meta charset="utf-8"><body style="font:24px Helvetica;line-height:1.5"><p>Oi, Marina! A reunião passou para segunda-feira, às 10h30. O evento vai ser no dia 15/01, a 3 km daqui. Se der tempo, leia o roteiro antes e me diga o que achou.</p><p><br></p></body></html>
H
textutil -convert rtf -output "/tmp/Recado da equipe.rtf" /tmp/r.html
open -a TextEdit "/tmp/Recado da equipe.rtf"; sleep 5
osascript -e 'tell application "System Events" to tell process "TextEdit" to set position of window 1 to {240, 110}' -e 'tell application "System Events" to tell process "TextEdit" to set size of window 1 to {800, 420}'
/tmp/mao video/aquece.txt out $(date +%s); bash video/cena.sh usar; bash video/cena.sh ajustes; bash video/cena.sh rapido
grep -vE "settings open" ~/Library/Logs/ai.fazer.reader/*.log | tail -30

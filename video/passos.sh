gh release download v0.6.0 -R fazer-ai/audie -p '*aarch64.dmg' -D /tmp/dmgs; hdiutil attach -quiet -nobrowse -mountpoint /tmp/dmg /tmp/dmgs/*.dmg
cp -R /tmp/dmg/*.app /Applications/; hdiutil detach -quiet /tmp/dmg; open "$(ls -d /Applications/*audie*.app)"; sleep 8
say -v Luciana -r 175 -o /tmp/frase.aiff "Amanhã às nove eu passo aí e levo o pão de queijo."
bash video/cena.sh passos
tail -15 ~/Library/Logs/ai.fazer.reader/*.log

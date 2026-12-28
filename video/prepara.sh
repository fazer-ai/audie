# A clean Mac in Portuguese, with a 2560x1440 screen and a loopback for sound and microphone.
set +e; mkdir -p out
defaults write -g AppleLanguages '("pt-BR")'; defaults write -g AppleLocale pt_BR
defaults write com.apple.dock autohide -bool true; defaults write com.apple.dock tilesize 44
defaults write -g AppleShowScrollBars WhenScrolling
defaults write com.apple.finder CreateDesktop -bool false
(clang -fobjc-arc -framework Cocoa video/tela.m -o /tmp/tela; swiftc -O video/mao.swift -o /tmp/mao; swiftc -O video/grava.swift -o /tmp/grava) &
HOMEBREW_NO_AUTO_UPDATE=1 brew install -q ffmpeg blackhole-2ch switchaudio-osx >/dev/null 2>&1; wait
sudo killall coreaudiod; sleep 3
SwitchAudioSource -t output -s "BlackHole 2ch"; SwitchAudioSource -t input -s "BlackHole 2ch"
(/tmp/tela 1280 720 > out/tela.txt 2>&1 &); sleep 6; cat out/tela.txt
osascript -e 'tell application "System Events" to tell every desktop to set picture to "/System/Library/Desktop Pictures/Solid Colors/Silver.png"'
killall Dock Finder SystemUIServer ControlCenter NotificationCenter 2>/dev/null
osascript -e 'tell application "System Events" to set visible of every process whose background only is false to false'
sleep 4
# The phrases to dictate, read by the app itself in an earlier run. No sound goes into git.
gh run download 52317782930 -R fazer-ai/audie -n voz -D /tmp/voz
cp /tmp/voz/history-audio/jYacxMYrz56jRP3k.wav video/fala1.wav && ffmpeg -y -v error -ss 1.3 -i /tmp/voz/history-audio/ynyUlmeCI7rFfmx8.wav -c:a pcm_s16le video/fala2.wav || { echo "no voice"; exit 1; }

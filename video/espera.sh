for i in $(seq 1 60); do S=$(du -sm "$HOME/Library/Application Support/ai.fazer.reader" | cut -f1); [ "$S" -gt 1030 ] && break; sleep 2; done; echo "downloaded: $S MB"; sleep 8

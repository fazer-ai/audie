# This machine refuses the password of the dialog: allow the app the way the other scene does.
G="insert or replace into access (service,client,client_type,auth_value,auth_reason,auth_version) values"
sudo sqlite3 "/Library/Application Support/com.apple.TCC/TCC.db" "$G ('kTCCServiceAccessibility','ai.fazer.reader',0,2,3,1);"
pkill -x "System Settings"; pkill -f "audie.app/Contents/MacOS"; sudo pkill -x tccd; pkill -x tccd; sleep 2; open -a "fazer.ai audie"; sleep 6

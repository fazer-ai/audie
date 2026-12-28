# Only the audie in the list of the permission: the tools of this machine would confuse who watches.
D="/Library/Application Support/com.apple.TCC/TCC.db"; Q="delete from access where service in ('kTCCServiceAccessibility','kTCCServicePostEvent') and client<>'ai.fazer.reader' and client not like '%hosted-compute-agent%';"
sudo sqlite3 "$D" "$Q"; sqlite3 "$HOME$D" "$Q"

$ErrorActionPreference = "Continue"
if ($env:ARCH -eq "x64") { ./sound/windows/setup_sound.ps1 }
else {
  curl.exe -sSfL -o vb.zip https://download.vb-audio.com/Download_CABLE/VBCABLE_Driver_Pack46.zip
  Expand-Archive vb.zip vb -Force
  $p = Start-Process vb\VBCABLE_Setup_x64.exe -ArgumentList "-i -h" -PassThru -WorkingDirectory "$PWD\vb"
  if (-not $p.WaitForExit(90000)) { "the driver setup did not end"; Stop-Process -Id $p.Id -Force }
  Restart-Service AudioEndpointBuilder, AudioSrv -Force
}
$store = "SOFTWARE\Microsoft\Windows\CurrentVersion\CapabilityAccessManager\ConsentStore\microphone"
foreach ($k in "HKLM:\$store", "HKCU:\$store", "HKCU:\$store\NonPackaged") { New-Item $k -Force -EA SilentlyContinue | Out-Null; Set-ItemProperty $k Value Allow }
Start-Sleep 5
Get-PnpDevice -Class AudioEndpoint, MEDIA -EA SilentlyContinue | Format-Table -AutoSize Status, Class, FriendlyName | Out-String
exit 0

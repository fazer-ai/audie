$ErrorActionPreference="Continue"; $ProgressPreference="SilentlyContinue"; New-Item -ItemType Directory -Force out | Out-Null; $out=(Resolve-Path out).Path
Add-Type -AssemblyName System.Windows.Forms,System.Drawing
function Shot($n){ $b=[System.Windows.Forms.SystemInformation]::VirtualScreen; $i=New-Object System.Drawing.Bitmap $b.Width,$b.Height; $g=[System.Drawing.Graphics]::FromImage($i); try{$g.CopyFromScreen($b.X,$b.Y,0,0,$i.Size)}catch{"shot $n $_"}; $i.Save("$out\$n.png"); "$n $($b.Width)x$($b.Height)" }
"session $((Get-Process -Id $PID).SessionId) user $(whoami)"; query user; (Get-CimInstance Win32_OperatingSystem).Caption
Get-Process explorer,msedge,SearchHost,StartMenuExperienceHost -ErrorAction SilentlyContinue | select Name,Id,SessionId
Get-CimInstance Win32_VideoController | select Name,CurrentHorizontalResolution,CurrentVerticalResolution
"UAC $((Get-ItemProperty HKLM:\SOFTWARE\Microsoft\Windows\CurrentVersion\Policies\System).EnableLUA)"
"SS explorer: $((Get-ItemProperty HKLM:\SOFTWARE\Microsoft\Windows\CurrentVersion\Explorer -Name SmartScreenEnabled -EA SilentlyContinue).SmartScreenEnabled) policy: $((Get-ItemProperty HKLM:\SOFTWARE\Policies\Microsoft\Windows\System -EA SilentlyContinue).EnableSmartScreen)"
Get-Service WinDefend,SecurityHealthService,webthreatdefsvc -EA SilentlyContinue | select Name,Status
Shot 1-inicio
New-Item -Force HKLM:\SOFTWARE\Policies\Microsoft\Windows\System | Out-Null
Set-ItemProperty HKLM:\SOFTWARE\Policies\Microsoft\Windows\System EnableSmartScreen 1 -Type DWord; Set-ItemProperty HKLM:\SOFTWARE\Policies\Microsoft\Windows\System ShellSmartScreenLevel Warn
Set-ItemProperty HKLM:\SOFTWARE\Microsoft\Windows\CurrentVersion\Explorer SmartScreenEnabled Warn
$t=Get-Date; Install-Language pt-BR -CopyToSettings | Out-String; "lang $([int]((Get-Date)-$t).TotalSeconds) s"
Set-WinUserLanguageList (New-WinUserLanguageList pt-BR) -Force; Set-WinUILanguageOverride -Language pt-BR; Set-Culture pt-BR; Set-WinHomeLocation 32
Set-ItemProperty "HKCU:\Control Panel\Desktop" PreferredUILanguages @("pt-BR") -Type MultiString
Stop-Process -Name explorer -Force -EA SilentlyContinue; Start-Sleep 4; if(-not (Get-Process explorer -EA SilentlyContinue)){ Start-Process explorer }; Start-Sleep 12; Shot 2-explorer-pt
$arch= if($env:PROCESSOR_ARCHITECTURE -eq "ARM64"){"arm64"}else{"x64"}
$rel=Invoke-RestMethod https://api.github.com/repos/fazer-ai/audie/releases/tags/v0.6.0; $a=$rel.assets | ? { $_.name -match "$arch.*setup\.exe$" } | select -First 1; "asset $($a.name)"
$dl="$HOME\Downloads"; New-Item -ItemType Directory -Force $dl | Out-Null; $f=Join-Path $dl $a.name; curl.exe -sSfL -o $f $a.browser_download_url
Set-Content -LiteralPath $f -Stream Zone.Identifier -Value "[ZoneTransfer]`r`nZoneId=3`r`nHostUrl=$($a.browser_download_url)"
Start-Process explorer $dl; Start-Sleep 6; Shot 3-downloads
Start-Process explorer "`"$f`""; Start-Sleep 12; Shot 4-aviso
Get-Process | ? { $_.MainWindowTitle -or $_.Name -match "smartscreen|setup" } | select Name,MainWindowTitle
Start-Process msedge "https://fazer.ai/audie/download"; Start-Sleep 15; Shot 5-edge

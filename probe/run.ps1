param([string]$App)
$ErrorActionPreference = "Continue"
[Console]::OutputEncoding = [Text.Encoding]::UTF8
$env:PYTHONIOENCODING = "utf-8"
$root = (Get-Location).Path; $w = "$root\probe\www"; $exe = "$root\bin\uiaprobe.exe"
New-Item -ItemType Directory -Force out | Out-Null
$txt = "$env:RUNNER_TEMP\sample.txt"; Copy-Item "$w\sample.txt" $txt
Get-CimInstance Win32_OperatingSystem | ForEach-Object { "OS $($_.Caption) $($_.BuildNumber)" }
"EnableLUA $((Get-ItemProperty HKLM:\SOFTWARE\Microsoft\Windows\CurrentVersion\Policies\System).EnableLUA)"
Get-Process WWAHost, UserOOBEBroker, CloudExperienceHostBroker, SystemPropertiesPerformance -ErrorAction SilentlyContinue | ForEach-Object { "closing $($_.Name)"; $_ | Stop-Process -Force }
try { Set-DisplayResolution -Width 1280 -Height 800 -Force -ErrorAction Stop } catch { "resolution: $_" }
function Probe { param([string]$n, [string[]]$a) & $exe --out "$root\out\$n" --has "família" @a 2>&1 | Tee-Object -FilePath "$root\out\$n.txt" }
function Ver($p) { "VERSION $p $((Get-Item $p).VersionInfo.ProductVersion)" }
function Web([string]$name, [string]$path, [string[]]$flags, [string]$class) {
  Ver $path
  $url = "file:///" + ($w -replace '\\', '/')
  if ($name -eq "chromeheavy") {
    Start-Process $path -ArgumentList ($flags + "$url/heavy.html")
    Probe "$name-cold" @("--title", "probe-heavy", "--class", $class, "--settle", "9000", "--click", "500,400", "--wait", "1500", "--warm", "30000"); return
  }
  if ($name -eq "firefox") {
    Start-Process $path -ArgumentList ($flags + "$url/plain.html")
    Probe "$name-cold-drag" @("--title", "probe-plain", "--class", $class, "--settle", "6000", "--click", "700,500", "--drag", "120,250,500,420", "--has", "a", "--warm", "8000")
  }
  Start-Process $path -ArgumentList ($flags + "$url/page.html")
  Probe "$name-page" @("--title", "probe-page", "--class", $class, "--settle", "6000", "--click", "500,400", "--wait", "1500")
  "-- a second client, a new process, on the same page"
  Probe "$name-page-again" @("--title", "probe-", "--class", $class, "--again", "1", "--wheel", "0")
  Start-Process $path -ArgumentList ($flags + "$url/plain.html")
  Probe "$name-plain-selectall" @("--title", "probe-plain", "--class", $class, "--settle", "4000", "--click", "700,500", "--keys", "ctrl+a", "--wheel", "3")
  Probe "$name-plain-drag" @("--title", "probe-plain", "--class", $class, "--settle", "500", "--click", "700,500", "--drag", "120,250,500,420", "--has", "a", "--wheel", "0")
  foreach ($x in "ce", "frame", "heavy") {
    Start-Process $path -ArgumentList ($flags + "$url/$x.html")
    $k = if ($x -eq "ce") { "ctrl+home down" + " shift+down" * 13 } else { "" }
    Probe "$name-$x" @("--title", "probe-$x", "--class", $class, "--settle", "6000", "--click", "500,400", "--keys", $k, "--wait", "1200")
  }
  Start-Process $path -ArgumentList ($flags + "$url/area.html")
  Probe "$name-textarea" @("--title", "probe-area", "--class", $class, "--settle", "4000", "--click", "300,300", "--keys", ("ctrl+home down" + " shift+down" * 13))
}
function Forms([string]$body) { $f = "$env:RUNNER_TEMP\f$(Get-Random).ps1"; Set-Content $f $body -Encoding utf8BOM; Start-Process powershell -ArgumentList "-STA", "-ExecutionPolicy", "Bypass", "-File", $f }
$sel = @("--keys", ("ctrl+home down" + " shift+down" * 13))
$box = @'
Add-Type -AssemblyName System.Windows.Forms, System.Drawing
$f = New-Object Windows.Forms.Form; $f.Text = "TITLE"; $f.Width = 860; $f.Height = 690
$t = New-Object Windows.Forms.TYPE; $t.Multiline = $true; $t.Dock = "Fill"; $t.ScrollBars = "Vertical"; $t.Font = New-Object Drawing.Font("Segoe UI", 12)
$t.Text = [IO.File]::ReadAllText("SAMPLE"); $f.Controls.Add($t)
$m = New-Object Windows.Forms.Timer; $m.Interval = 200; $m.Add_Tick({ if (Test-Path "FLAG") { Remove-Item "FLAG"; [Threading.Thread]::Sleep(110000) } }); $m.Start()
[Windows.Forms.Application]::Run($f)
'@
function Box([string]$title, [string]$type, [string]$flag) { Forms ($box -creplace "TITLE", $title -creplace "TYPE", $type -creplace "SAMPLE", $txt -creplace "FLAG", $flag) }
switch ($App) {
  "notepad" {
    Get-AppxPackage *Notepad* | ForEach-Object { "APPX $($_.Name) $($_.Version)" }
    Start-Process notepad.exe $txt
    Probe "notepad" (@("--title", "sample", "--click", "400,400") + $sel)
    "-- medium integrity client against a high integrity window"
    Probe "notepad-from-medium" (@("--title", "sample", "--click", "400,400", "--medium", "1", "--wheel", "0") + $sel)
  }
  "edge" { Web "edge" "C:\Program Files (x86)\Microsoft\Edge\Application\msedge.exe" @("--no-first-run", "--new-window") "Chrome_WidgetWin_1" }
  "chrome" { Web "chrome" "C:\Program Files\Google\Chrome\Application\chrome.exe" @("--no-first-run", "--no-default-browser-check", "--new-window") "Chrome_WidgetWin_1" }
  "electron" {
    New-Item -ItemType Directory -Force "$env:RUNNER_TEMP\el" | Out-Null; Push-Location "$env:RUNNER_TEMP\el"; npm init -y | Out-Null; npm i electron 2>&1 | Select-Object -Last 2; node node_modules/electron/install.js; Pop-Location
    $e = "$env:RUNNER_TEMP\el\node_modules\electron\dist\electron.exe"; "VERSION electron $(Get-Content "$env:RUNNER_TEMP\el\node_modules\electron\dist\version")"
    Start-Process $e -ArgumentList "file:///$($w -replace '\\', '/')/plain.html"
    Probe "electron-drag" @("--title", "probe-plain", "--settle", "6000", "--click", "700,500", "--drag", "120,250,500,420", "--has", "a")
    Probe "electron-again" @("--title", "probe-plain", "--again", "1", "--click", "700,500", "--drag", "120,250,500,420", "--has", "a")
  }
  "chromeheavy" { Web "chromeheavy" "C:\Program Files\Google\Chrome\Application\chrome.exe" @("--no-first-run", "--no-default-browser-check", "--new-window") "Chrome_WidgetWin_1" }
  "firefox" { New-Item -ItemType Directory -Force "C:\Program Files\Mozilla Firefox\distribution" | Out-Null
    Set-Content "C:\Program Files\Mozilla Firefox\distribution\policies.json" '{"policies":{"SkipTermsOfUse":true,"DisableTelemetry":true,"OverrideFirstRunPage":"","OverridePostUpdatePage":"","DontCheckDefaultBrowser":true}}'
    Web "firefox" "C:\Program Files\Mozilla Firefox\firefox.exe" @("-new-window") "MozillaWindowClass" }
  "edgepdf" {
    $e = "C:\Program Files (x86)\Microsoft\Edge\Application\msedge.exe"; Ver $e
    $u = "file:///" + ($w -replace '\\', '/') + "/plain.html"
    Start-Process $e -Wait -ArgumentList "--headless", "--user-data-dir=$env:RUNNER_TEMP\h", "--no-pdf-header-footer", "--print-to-pdf=$env:RUNNER_TEMP\probe-doc.pdf", $u
    Get-Item "$env:RUNNER_TEMP\probe-doc.pdf"
    Start-Process $e -ArgumentList "--no-first-run", "--new-window", "file:///$($env:RUNNER_TEMP -replace '\\','/')/probe-doc.pdf"
    Probe "edge-pdf" @("--title", "probe-", "--class", "Chrome_WidgetWin_1", "--settle", "9000", "--click", "430,560", "--drag", "85,292,560,420", "--warm", "20000", "--has", "a")
    Probe "edge-pdf-all" @("--title", "probe-", "--class", "Chrome_WidgetWin_1", "--settle", "500", "--click", "430,560", "--keys", "ctrl+a", "--wait", "2500", "--warm", "10000", "--has", "a")
  }
  "vscode" {
    Invoke-WebRequest "https://update.code.visualstudio.com/latest/win32-x64-archive/stable" -OutFile "$env:RUNNER_TEMP\c.zip"
    7z x "$env:RUNNER_TEMP\c.zip" "-o$env:RUNNER_TEMP\code" -y | Select-Object -Last 2
    $c = "$env:RUNNER_TEMP\code\Code.exe"; Ver $c
    (Get-Content $txt -Encoding utf8) -join "`n`n" | Set-Content "$env:RUNNER_TEMP\doc.md" -Encoding utf8
    foreach ($m in "auto", "on") {
      $d = "$env:RUNNER_TEMP\vs-$m"; New-Item -ItemType Directory -Force "$d\User" | Out-Null
      Set-Content "$d\User\settings.json" "{""editor.accessibilitySupport"":""$m"",""editor.wordWrap"":""on"",""workbench.startupEditor"":""none"",""security.workspace.trust.enabled"":false,""update.mode"":""none"",""telemetry.telemetryLevel"":""off"",""chat.disableAIFeatures"":true,""window.title"":""vs-$m `${activeEditorShort}"",""workbench.secondarySideBar.defaultVisibility"":""hidden""}"
      Start-Process $c -ArgumentList "--user-data-dir=$d", "--extensions-dir=$d\ext", "--disable-extensions", "--skip-welcome", "--skip-release-notes", "-n", $txt
      Probe "vscode-$m-editor" (@("--title", "vs-$m", "--settle", "15000", "--click", "500,400") + $sel)
      Start-Process $c -ArgumentList "--user-data-dir=$d", "-r", "$env:RUNNER_TEMP\doc.md"; Start-Sleep 4
      Probe "vscode-$m-preview" @("--title", "vs-$m", "--settle", "500", "--click", "500,300", "--keys", "ctrl+shift+v", "--wait", "4000", "--nocopy", "1", "--wheel", "0", "--warm", "200")
      Probe "vscode-$m-preview-sel" @("--title", "vs-$m", "--again", "1", "--click", "600,450", "--keys", "ctrl+a")
    }
  }
  "conhost" {
    Start-Process conhost.exe -ArgumentList "powershell -NoExit -Command `$host.UI.RawUI.WindowTitle='probe-conhost'; Get-Content -Encoding UTF8 $txt"
    Probe "conhost" @("--class", "ConsoleWindowClass", "--title", "probe-conhost", "--settle", "6000", "--drag", "60,300,400,420", "--has", "a")
  }
  "wt" {
    $wt = (Get-Command wt.exe -ErrorAction SilentlyContinue).Source; "wt: $wt"
    if (-not $wt) {
      Invoke-WebRequest "https://github.com/microsoft/terminal/releases/download/v1.22.11141.0/Microsoft.WindowsTerminal_1.22.11141.0_x64.zip" -OutFile "$env:RUNNER_TEMP\wt.zip"
      Expand-Archive "$env:RUNNER_TEMP\wt.zip" "$env:RUNNER_TEMP\wt"; $wt = (Get-ChildItem -Recurse "$env:RUNNER_TEMP\wt" -Filter WindowsTerminal.exe)[0].FullName
    }
    Set-Content "$env:RUNNER_TEMP\t.ps1" "Get-Content -Encoding UTF8 '$txt' | Select-Object -First 20" -Encoding utf8BOM
    Start-Process $wt -ArgumentList "-w", "new", "new-tab", "--title", "probe-wt", "--suppressApplicationTitle", "powershell", "-NoLogo", "-ExecutionPolicy", "Bypass", "-NoExit", "-File", "$env:RUNNER_TEMP\t.ps1"
    Probe "wt" @("--class", "CASCADIA_HOSTING_WINDOW_CLASS", "--title", "probe-wt", "--settle", "8000", "--click", "300,200", "--keys", "ctrl+shift+a")
  }
  "native" {
    Box "probe-richedit" "RichTextBox" "$env:RUNNER_TEMP\nohang"
    Probe "richedit50" (@("--title", "probe-richedit", "--click", "400,400") + $sel)
    Box "probe-edit" "TextBox" "$env:RUNNER_TEMP\nohang2"
    Probe "win32-edit" (@("--title", "probe-edit", "--click", "400,400") + $sel)
    Forms (@'
Add-Type -AssemblyName PresentationFramework
$w = New-Object Windows.Window; $w.Title = "probe-wpf"; $w.Width = 860; $w.Height = 690
$t = New-Object Windows.Controls.TextBox; $t.TextWrapping = "Wrap"; $t.AcceptsReturn = $true; $t.VerticalScrollBarVisibility = "Auto"; $t.FontSize = 17
$t.Text = [IO.File]::ReadAllText("SAMPLE"); $w.Content = $t; $w.ShowDialog()
'@ -creplace "SAMPLE", $txt)
    Probe "wpf" (@("--title", "probe-wpf", "--click", "400,400") + $sel)
    foreach ($k in "default", "short") {
      $flag = "$env:RUNNER_TEMP\hang-$k"
      Box "probe-hang-$k" "RichTextBox" $flag
      $x = @("--title", "probe-hang-$k", "--click", "400,400", "--hang", $flag) + $sel
      if ($k -eq "short") { $x += @("--timeout", "300,300") }
      Probe "hang-$k" $x
    }
  }
  "libreoffice" {
    choco install libreoffice-fresh -y --no-progress | Select-Object -Last 4
    $s = "C:\Program Files\LibreOffice\program\soffice.exe"; Ver $s
    & "C:\Program Files\LibreOffice\program\soffice.com" --headless "--infilter=Text (encoded):UTF8" --convert-to odt --outdir $env:RUNNER_TEMP $txt
    Start-Process $s -ArgumentList "--nologo", "--norestore", "--writer", "$env:RUNNER_TEMP\sample.odt"
    Probe "libreoffice" (@("--title", "sample.odt", "--settle", "15000", "--keys", "esc", "--click", "430,330") + $sel)
  }
}
Add-Type -AssemblyName System.Drawing
Get-ChildItem out -Filter *.bmp | ForEach-Object { $b = [Drawing.Image]::FromFile($_.FullName); $b.Save(($_.FullName -replace 'bmp$', 'png')); $b.Dispose(); Remove-Item $_.FullName }
exit 0

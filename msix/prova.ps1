param([string]$Scene)
$ErrorActionPreference = "Continue"; $ProgressPreference = "SilentlyContinue"
$out = (Resolve-Path out).Path; $root = (Get-Location).Path
$APP = "ai.fazer.reader"; $NAME = "FazerAI.audieProva"
$ROAM = "$env:APPDATA\$APP"; $LOC = "$env:LOCALAPPDATA\$APP"; $NORMAL = "$env:LOCALAPPDATA\fazer.ai audie"
Start-Transcript "$out\log.txt" | Out-Null
Add-Type -AssemblyName System.Windows.Forms, System.Drawing, UIAutomationClient, UIAutomationTypes
Add-Type @"
using System; using System.Text; using System.Runtime.InteropServices;
public static class W {
 [DllImport("user32.dll")] public static extern void keybd_event(byte k,byte s,uint f,UIntPtr e);
 [DllImport("user32.dll")] public static extern int GetSystemMetrics(int i);
 [DllImport("user32.dll")] public static extern uint GetClipboardSequenceNumber();
 [DllImport("user32.dll")] public static extern IntPtr GetForegroundWindow();
 [DllImport("user32.dll")] public static extern uint GetWindowThreadProcessId(IntPtr h,out uint p);
 [DllImport("user32.dll")] public static extern bool SetForegroundWindow(IntPtr h);
 [DllImport("user32.dll")] public static extern bool ShowWindow(IntPtr h,int c);
 [DllImport("user32.dll",CharSet=CharSet.Unicode)] public static extern IntPtr FindWindowExW(IntPtr p,IntPtr a,string c,string t);
 public static void HideConsoles(){ IntPtr h=IntPtr.Zero; while((h=FindWindowExW(IntPtr.Zero,h,"ConsoleWindowClass",null))!=IntPtr.Zero) ShowWindow(h,0); while((h=FindWindowExW(IntPtr.Zero,h,"CASCADIA_HOSTING_WINDOW_CLASS",null))!=IntPtr.Zero) ShowWindow(h,6); }
 [DllImport("kernel32.dll")] static extern IntPtr OpenProcess(uint a,bool i,uint p);
 [DllImport("kernel32.dll")] static extern bool CloseHandle(IntPtr h);
 [DllImport("kernel32.dll",CharSet=CharSet.Unicode)] static extern int GetPackageFullName(IntPtr h,ref uint n,StringBuilder s);
 [DllImport("advapi32.dll")] static extern bool OpenProcessToken(IntPtr p,uint a,out IntPtr t);
 [DllImport("advapi32.dll")] static extern bool GetTokenInformation(IntPtr t,int c,IntPtr b,int l,out int n);
 [DllImport("advapi32.dll")] static extern IntPtr GetSidSubAuthority(IntPtr s,uint i);
 public static string Package(int pid){ IntPtr h=OpenProcess(0x1000,false,(uint)pid); uint n=300; var s=new StringBuilder(300); int r=GetPackageFullName(h,ref n,s); CloseHandle(h); return r==0?s.ToString():"none("+r+")"; }
 public static string Level(int pid){ IntPtr h=OpenProcess(0x1000,false,(uint)pid),t; if(!OpenProcessToken(h,8,out t)) return "?"; int n; IntPtr b=Marshal.AllocHGlobal(200); GetTokenInformation(t,25,b,200,out n); int l=Marshal.ReadInt32(GetSidSubAuthority(Marshal.ReadIntPtr(b),0)); GetTokenInformation(t,29,b,200,out n); int c=Marshal.ReadInt32(b); CloseHandle(t); CloseHandle(h); return "integrity 0x"+l.ToString("x")+" appContainer "+c; }
}
"@
function Say($t) { "[{0:HH:mm:ss}] {1}" -f (Get-Date), $t | Out-Host }
function Head($t) { "`n######## $t" | Out-Host }
function Shot($n) { $w = [W]::GetSystemMetrics(0); $h = [W]::GetSystemMetrics(1); $i = New-Object Drawing.Bitmap $w, $h; $g = [Drawing.Graphics]::FromImage($i); try { $g.CopyFromScreen(0, 0, 0, 0, $i.Size) } catch { Say "shot $n $_" }; $i.Save("$out\$n.png"); $g.Dispose(); $i.Dispose() }
function Keys([byte[]]$ks, $hold = 90) { foreach ($k in $ks) { [W]::keybd_event($k, 0, 0, [UIntPtr]::Zero); Start-Sleep -Milliseconds 40 }; Start-Sleep -Milliseconds $hold; [array]::Reverse($ks); foreach ($k in $ks) { [W]::keybd_event($k, 0, 2, [UIntPtr]::Zero); Start-Sleep -Milliseconds 40 } }
function Front { $p = 0; [W]::GetWindowThreadProcessId([W]::GetForegroundWindow(), [ref]$p) | Out-Null; (Get-Process -Id $p -EA SilentlyContinue).ProcessName }
function Apps { @(Get-CimInstance Win32_Process | Where-Object { $_.Name -in "fazer-ai-audie.exe", "espeak-ng.exe" }) }
function Report { foreach ($p in (Apps)) { Say "process $($p.ProcessId) $($p.Name) | $($p.ExecutablePath) | args: $(($p.CommandLine -replace '^("[^"]*"|\S+)','')) | package $([W]::Package($p.ProcessId)) | $([W]::Level($p.ProcessId))" } }
function StopApp { Apps | ForEach-Object { Stop-Process -Id $_.ProcessId -Force -EA SilentlyContinue }; Start-Sleep 3 }
function Find($re, $secs = 20, [switch]$Quiet) {
  $end = (Get-Date).AddSeconds($secs); $seen = @{}
  while ((Get-Date) -lt $end) {
    foreach ($p in (Get-Process fazer-ai-audie -EA SilentlyContinue)) {
      $c = New-Object Windows.Automation.PropertyCondition ([Windows.Automation.AutomationElement]::ProcessIdProperty), $p.Id
      foreach ($w in [Windows.Automation.AutomationElement]::RootElement.FindAll("Children", $c)) {
        foreach ($e in $w.FindAll("Descendants", [Windows.Automation.Condition]::TrueCondition)) { try { $n = $e.Current.Name; if ($n) { $seen[$n] = 1 }; if ($n -match $re) { return $e } } catch {} }
      }
    }
    Start-Sleep -Milliseconds 700
  }
  if (-not $Quiet) { Say "not found: $re | on screen: $($seen.Keys -join ' ; ')" }
}
function Click($re, $secs = 30) {
  $e = Find $re $secs; if (-not $e) { return $false }
  $p = $null
  if ($e.TryGetCurrentPattern([Windows.Automation.InvokePattern]::Pattern, [ref]$p)) { $p.Invoke(); Say "clicked: $($e.Current.Name)"; return $true }
  if ($e.TryGetCurrentPattern([Windows.Automation.TogglePattern]::Pattern, [ref]$p)) { $p.Toggle(); Say "toggled: $($e.Current.Name)"; return $true }
  Say "no way to click: $($e.Current.Name) $($e.Current.ControlType.ProgrammaticName)"; $false
}
function Screen { $n = @(); foreach ($p in (Get-Process fazer-ai-audie -EA SilentlyContinue)) { $c = New-Object Windows.Automation.PropertyCondition ([Windows.Automation.AutomationElement]::ProcessIdProperty), $p.Id; foreach ($w in [Windows.Automation.AutomationElement]::RootElement.FindAll("Children", $c)) { foreach ($e in $w.FindAll("Descendants", [Windows.Automation.Condition]::TrueCondition)) { $n += $e.Current.Name } } }; Say "on screen: $(($n | Where-Object { $_ } | Select-Object -Unique) -join ' ; ')" }
function Cache { if ($script:pfn) { "$env:LOCALAPPDATA\Packages\$script:pfn\LocalCache" } }
# Where a file of the app is: what the package keeps for itself comes first, as Windows does.
function Where-Is($rel, $base = "Roaming") { $real = if ($base -eq "Roaming") { "$ROAM\$rel" } else { "$LOC\$rel" }; $c = Cache; if ($c -and (Test-Path "$c\$base\$APP\$rel")) { "$c\$base\$APP\$rel" } elseif (Test-Path $real) { $real } }
function Tree($t) {
  Head "files: $t"
  $dirs = @("$ROAM", "$LOC"); if (Cache) { $dirs += "$(Cache)\Roaming", "$(Cache)\Local" }
  foreach ($d in $dirs) { if (-not (Test-Path $d)) { Say "$d : is not there"; continue }
    $f = @(Get-ChildItem $d -Recurse -File -Force -EA SilentlyContinue); Say "$d : $($f.Count) files, $([math]::Round(($f | Measure-Object Length -Sum).Sum/1MB,1)) MB"
    $f | Where-Object { $_.FullName -notmatch "EBWebView" } | ForEach-Object { "      $($_.FullName.Substring($d.Length))  $($_.Length)" } | Out-Host
    $wv = @($f | Where-Object { $_.FullName -match "EBWebView" }).Count; if ($wv) { "      (EBWebView: $wv files)" | Out-Host } }
}
function Settings($json) { $at = Where-Is "settings.json"; if (-not $at -and (Cache) -and (Test-Path "$(Cache)\Roaming\$APP")) { $at = "$(Cache)\Roaming\$APP\settings.json" } elseif (-not $at) { New-Item -ItemType Directory -Force $ROAM | Out-Null }; if (-not $at) { $at = "$ROAM\settings.json" }; [IO.File]::WriteAllText($at, $json); Say "settings written to $at" }
function Json($step, $read = "true", $dict = "true", $login = "false") { '{"version":1,"language":"pt-BR","launchAtLogin":' + $login + ',"onboarding":{"step":"' + $step + '","reading":' + $read + ',"dictation":' + $dict + '}}' }
function History {
  $t = "$env:RUNNER_TEMP\db$(Get-Random)"; New-Item -ItemType Directory $t | Out-Null
  $dirs = @($ROAM); if (Cache) { $dirs += "$(Cache)\Roaming\$APP" }
  foreach ($d in $dirs) { Get-ChildItem $d -Filter "history.sqlite3*" -EA SilentlyContinue | ForEach-Object { Copy-Item $_.FullName $t -Force; Say "database file $($_.FullName) $($_.Length)" } }
  [IO.File]::WriteAllText("$t\q.py", "import sqlite3,sys,glob`nsys.stdout.reconfigure(encoding='utf-8')`nfor f in glob.glob(sys.argv[1]+'/*.sqlite3'):`n  c=sqlite3.connect(f)`n  try:`n    for r in c.execute('select id,kind,language,voice,duration_ms,audio_file,text from entry'): print('ENTRY',r)`n  except Exception as e: print(f,e)`n")
  [Console]::OutputEncoding = [Text.Encoding]::UTF8; python -I "$t\q.py" $t | Out-Host
}
function Toggle($re, $process, $secs = 20) { $end = (Get-Date).AddSeconds($secs); while ((Get-Date) -lt $end) { foreach ($w in [Windows.Automation.AutomationElement]::RootElement.FindAll("Children", [Windows.Automation.Condition]::TrueCondition)) { foreach ($e in $w.FindAll("Descendants", [Windows.Automation.Condition]::TrueCondition)) { try { $p = $null; if ($e.Current.Name -match $re -and $e.TryGetCurrentPattern([Windows.Automation.TogglePattern]::Pattern, [ref]$p)) { $was = $p.Current.ToggleState; $p.Toggle(); Start-Sleep 3; Say "toggled $($e.Current.Name): $was to $($p.Current.ToggleState)"; return } } catch {} } }; Start-Sleep 1 }; Say "no switch $re" }
function Others2($v) { $k = "HKCU:\SOFTWARE\Microsoft\Windows\CurrentVersion\CapabilityAccessManager\ConsentStore\microphone\NonPackaged"; if (-not (Test-Path $k)) { New-Item $k -Force | Out-Null }; Set-ItemProperty $k Value $v; Say "consent of desktop apps now: $v" }
function Settings-Now { $at = Where-Is "settings.json"; Say "settings: launchAtLogin $((Get-Content $at -Raw -Encoding UTF8 | ConvertFrom-Json).launchAtLogin)" }
function Logs { Head "log of the app"; foreach ($d in "$LOC\logs", "$(Cache)\Local\$APP\logs") { if ($d -and (Test-Path $d)) { Get-ChildItem $d | ForEach-Object { Say $_.FullName; Get-Content $_.FullName -Encoding UTF8 | Out-Host; Copy-Item $_.FullName "$out\app-$(Get-Random -Max 999)-$($_.Name)" } } } }
# As a person does it: without the powers of an administrator, which the machine of the CI has.
function User($exe, $arguments) {
  $n = "u$(Get-Random)"; $a = if ($arguments) { New-ScheduledTaskAction -Execute $exe -Argument $arguments } else { New-ScheduledTaskAction -Execute $exe }
  Register-ScheduledTask -TaskName $n -Action $a -Principal (New-ScheduledTaskPrincipal -UserId "$env:USERDOMAIN\$env:USERNAME" -LogonType Interactive -RunLevel Limited) -Settings (New-ScheduledTaskSettingsSet -AllowStartIfOnBatteries -ExecutionTimeLimit 0) | Out-Null
  Start-ScheduledTask $n
}
function InstallNormal($exe) { $p = Start-Process $exe -ArgumentList /S -Wait -PassThru; Say "setup ended with $($p.ExitCode)"; Get-ChildItem $NORMAL | ForEach-Object { "      $($_.Name) $($_.Length)" } | Out-Host }
function KitTool($n) { $k = "${env:ProgramFiles(x86)}\Windows Kits\10\bin"; $a = $env:ARCH; $f = Get-ChildItem "$k\10.*\$a\$n", "$k\10.*\x64\$n" -EA SilentlyContinue | Sort-Object { $_.FullName -match "\\$a\\" }, FullName | Select-Object -Last 1; $f.FullName }
function Pack($from, $version, [switch]$Free) {
  Head "pack $version"
  $l = "$root\layout-$version"; Remove-Item $l -Recurse -Force -EA SilentlyContinue; Copy-Item $from $l -Recurse; Remove-Item "$l\uninstall.exe" -EA SilentlyContinue; New-Item -ItemType Directory "$l\Assets" | Out-Null
  $src = [Drawing.Image]::FromFile("$root\desktop\app\icons\128x128@2x.png")
  foreach ($s in @(50, "StoreLogo"), @(44, "Square44x44Logo"), @(150, "Square150x150Logo")) { $b = New-Object Drawing.Bitmap $s[0], $s[0]; $g = [Drawing.Graphics]::FromImage($b); $g.InterpolationMode = "HighQualityBicubic"; $g.DrawImage($src, 0, 0, $s[0], $s[0]); $b.Save("$l\Assets\$($s[1]).png"); $g.Dispose(); $b.Dispose() }
  $props = ""; $cap = ""
  if ($Free) { $props = "<desktop6:RegistryWriteVirtualization>disabled</desktop6:RegistryWriteVirtualization><desktop6:FileSystemWriteVirtualization>disabled</desktop6:FileSystemWriteVirtualization>"; $cap = '<rescap:Capability Name="unvirtualizedResources"/>' }
  $m = @"
<?xml version="1.0" encoding="utf-8"?>
<Package xmlns="http://schemas.microsoft.com/appx/manifest/foundation/windows10" xmlns:uap="http://schemas.microsoft.com/appx/manifest/uap/windows10" xmlns:uap10="http://schemas.microsoft.com/appx/manifest/uap/windows10/10" xmlns:desktop="http://schemas.microsoft.com/appx/manifest/desktop/windows10" xmlns:desktop6="http://schemas.microsoft.com/appx/manifest/desktop/windows10/6" xmlns:rescap="http://schemas.microsoft.com/appx/manifest/foundation/windows10/restrictedcapabilities" IgnorableNamespaces="uap uap10 desktop desktop6 rescap">
  <Identity Name="$NAME" Publisher="CN=audie-prova" Version="$version" ProcessorArchitecture="$env:ARCH"/>
  <Properties><DisplayName>fazer.ai audie prova</DisplayName><PublisherDisplayName>prova</PublisherDisplayName><Logo>Assets\StoreLogo.png</Logo>$props</Properties>
  <Dependencies><TargetDeviceFamily Name="Windows.Desktop" MinVersion="10.0.19041.0" MaxVersionTested="10.0.26100.0"/></Dependencies>
  <Resources><Resource Language="pt-BR"/><Resource Language="en-US"/></Resources>
  <Applications><Application Id="audie" Executable="fazer-ai-audie.exe" uap10:RuntimeBehavior="packagedClassicApp" uap10:TrustLevel="mediumIL">
    <uap:VisualElements DisplayName="fazer.ai audie prova" Description="Technical proof" BackgroundColor="transparent" Square150x150Logo="Assets\Square150x150Logo.png" Square44x44Logo="Assets\Square44x44Logo.png"/>
    <Extensions><desktop:Extension Category="windows.startupTask" Executable="fazer-ai-audie.exe" EntryPoint="Windows.FullTrustApplication" uap10:Parameters="--hidden"><desktop:StartupTask TaskId="audieLogin" Enabled="false" DisplayName="fazer.ai audie prova"/></desktop:Extension></Extensions>
  </Application></Applications>
  <Capabilities><Capability Name="internetClient"/><rescap:Capability Name="runFullTrust"/>$cap<DeviceCapability Name="microphone"/></Capabilities>
</Package>
"@
  [IO.File]::WriteAllText("$l\AppxManifest.xml", $m); if (-not $Free) { [IO.File]::WriteAllText("$out\AppxManifest.xml", $m) }
  $f = "$root\audie-$version.msix"
  & (KitTool makeappx.exe) pack /o /d $l /p $f 2>&1 | Select-Object -Last 4 | Out-Host
  if (-not $script:cert) { $script:cert = New-SelfSignedCertificate -Type Custom -Subject "CN=audie-prova" -KeyUsage DigitalSignature -CertStoreLocation Cert:\CurrentUser\My -TextExtension "2.5.29.37={text}1.3.6.1.5.5.7.3.3", "2.5.29.19={text}"; Export-Certificate -Cert $script:cert -FilePath "$env:RUNNER_TEMP\c.cer" | Out-Null; foreach ($s in "TrustedPeople", "Root") { Import-Certificate -FilePath "$env:RUNNER_TEMP\c.cer" -CertStoreLocation "Cert:\LocalMachine\$s" | Out-Null } }
  & (KitTool signtool.exe) sign /fd SHA256 /sha1 $script:cert.Thumbprint $f 2>&1 | Out-Host
  Say "$f $([math]::Round((Get-Item $f).Length/1MB,1)) MB"; $script:msix = $f
}
function InstallMsix { Head "install the MSIX"; try { Add-AppxPackage $script:msix -ErrorAction Stop } catch { Say "FAILED: $_" }; $k = Get-AppxPackage $NAME; $script:pfn = $k.PackageFamilyName; $script:where = $k.InstallLocation; Say "$($k.PackageFullName) in $($k.InstallLocation), status $($k.Status), signature $($k.SignatureKind)" }
function OpenMsix($secs = 20) { User "explorer.exe" "shell:AppsFolder\$($script:pfn)!audie"; Start-Sleep $secs; $a = Apps; Say "alive after $secs s: $(@($a).Count)"; Report; Say "WebView2: $(@(Get-CimInstance Win32_Process -Filter "Name='msedgewebview2.exe'" | Where-Object { $_.CommandLine -match 'fazer|ai\.fazer' }).Count) processes, folder $((Get-CimInstance Win32_Process -Filter "Name='msedgewebview2.exe'" | Where-Object { $_.CommandLine -match 'user-data-dir="?([^"]*fazer[^"]*?)"? ' } | Select-Object -First 1 | ForEach-Object { $matches[1] }))" }
function Inside($code) { $f = "$env:RUNNER_TEMP\in$(Get-Random).ps1"; $r = "$f.txt"; [IO.File]::WriteAllText($f, "& { $code } *>&1 | Out-File -Encoding utf8 '$r'"); Invoke-CommandInDesktopPackage -PackageFamilyName $script:pfn -AppId audie -Command powershell.exe -Args "-NoProfile -ExecutionPolicy Bypass -File $f" -PreventBreakaway; for ($i = 0; $i -lt 40 -and -not (Test-Path $r); $i++) { Start-Sleep 1 }; Start-Sleep 4; if (Test-Path $r) { Get-Content $r -Encoding UTF8 | Where-Object { $_ } | ForEach-Object { "      in the package: $_" } | Out-Host } else { Say "nothing came from inside" } }
function RunKey($t) { Say "Run ($t), seen from outside:"; $k = Get-Item HKCU:\Software\Microsoft\Windows\CurrentVersion\Run; $k.Property | ForEach-Object { "      $_ = $($k.GetValue($_))" } | Out-Host; if ($script:pfn -and (Get-AppxPackage $NAME)) { Inside 'reg query HKCU\Software\Microsoft\Windows\CurrentVersion\Run' } }
function WaitModel($id, $secs = 600) { $t = Get-Date; while (((Get-Date) - $t).TotalSeconds -lt $secs) { $at = Where-Is "speech-models\$id"; if ($at) { Say "model $id installed in $at after $([int]((Get-Date)-$t).TotalSeconds) s"; return }; Start-Sleep 3 }; Say "model $id DID NOT ARRIVE"; Screen; Shot "sem-$id" }
function Notepad($text) { $f = "$env:USERPROFILE\Documents\nota-$(Get-Random -Max 9999).txt"; New-Item -ItemType Directory -Force (Split-Path $f) | Out-Null; [IO.File]::WriteAllText($f, $text, (New-Object Text.UTF8Encoding $true)); Get-Process notepad -EA SilentlyContinue | Stop-Process -Force; User "notepad.exe" $f; Start-Sleep 6; [W]::HideConsoles(); $n = Get-Process notepad | Where-Object MainWindowHandle | Select-Object -First 1; for ($i = 0; $i -lt 6 -and (Front) -ne "notepad"; $i++) { Keys 0x12 20; [W]::ShowWindow($n.MainWindowHandle, 6) | Out-Null; [W]::ShowWindow($n.MainWindowHandle, 9) | Out-Null; [W]::SetForegroundWindow($n.MainWindowHandle) | Out-Null; Start-Sleep 1 }; Say "in front: $(Front), notepad $([W]::Level($n.Id))"; $n }
function NotepadText($n) { $w = [Windows.Automation.AutomationElement]::FromHandle($n.MainWindowHandle); foreach ($t in [Windows.Automation.ControlType]::Document, [Windows.Automation.ControlType]::Edit) { $e = $w.FindFirst("Descendants", (New-Object Windows.Automation.PropertyCondition ([Windows.Automation.AutomationElement]::ControlTypeProperty), $t)); if ($e) { $p = $null; if ($e.TryGetCurrentPattern([Windows.Automation.TextPattern]::Pattern, [ref]$p)) { return $p.DocumentRange.GetText(-1) }; if ($e.TryGetCurrentPattern([Windows.Automation.ValuePattern]::Pattern, [ref]$p)) { return $p.Current.Value } } } }
function TryRead($tag) {
  Head "read the selection of Notepad with the shortcut ($tag)"
  $n = Notepad "O relógio da cozinha parou às três e quinze, e ninguém percebeu."
  if ((Front) -ne "notepad") { Start-Sleep 5; $n = Notepad "O relógio da cozinha parou às três e quinze, e ninguém percebeu." }
  Keys 0x11, 0x41; Start-Sleep 1; [Windows.Forms.Clipboard]::SetText("sentinela"); $before = [W]::GetClipboardSequenceNumber()
  Keys 0x11, 0x10, 0x53
  $workers = @{}; for ($i = 0; $i -lt 45; $i++) { Start-Sleep -Milliseconds 700; foreach ($p in (Apps)) { $workers["$($p.Name)$($p.CommandLine -replace '^("[^"]*"|\S+)','')"] = $p }; if ($i -in 8, 14, 20, 26) { Shot "$tag-lendo-$i" } }
  Say "clipboard touched: $(([W]::GetClipboardSequenceNumber()) -ne $before), content: $([Windows.Forms.Clipboard]::GetText())"
  Say "processes seen: $($workers.Keys -join ' ; ')"; Report; Modules "tts"; History
}
function Modules($kind) { $p = Apps | Where-Object { $_.CommandLine -match "worker=$kind" } | Select-Object -First 1; if (-not $p) { Say "no worker $kind"; return }; Say "libraries of the worker $kind from outside System32, and the Vulkan and C runtime ones:"; (Get-Process -Id $p.ProcessId).Modules | Where-Object { $_.FileName -notmatch "\\System32\\|\\WinSxS\\" -or $_.ModuleName -match "vulkan|vcruntime|msvcp|dxcore" } | ForEach-Object { "      $($_.FileName)" } | Out-Host }
function Consent { $k = Get-Item "HKCU:\SOFTWARE\Microsoft\Windows\CurrentVersion\CapabilityAccessManager\ConsentStore\microphone\$($script:pfn)" -EA SilentlyContinue; if ($k) { $k.GetValue("Value") } else { "no entry" } }
function TryDictate($tag) {
  Head "dictate into Notepad with the shortcut ($tag)"
  $wav = $null; foreach ($d in @("$ROAM", "$(Cache)\Roaming\$APP")) { if (Test-Path $d) { $w = Get-ChildItem $d -Recurse -Filter *.wav -EA SilentlyContinue | Sort-Object Length | Select-Object -Last 1; if ($w) { $wav = $w.FullName } } }
  if ($script:wav) { $wav = $script:wav }; if (-not $wav) { Say "no sound to say"; return }; Say "saying $wav"
  python -I "$root\msix\pcm.py" $wav "$env:RUNNER_TEMP\fala.wav" | Out-Host
  $n = Notepad "Ditado: "; Keys 0x11, 0x23
  if ($script:pfn -and (Consent) -notmatch "Allow") {
    Keys 0x11, 0x20; Start-Sleep 4; Shot "$tag-pedido"; Say "consent while Windows asks: $(Consent)"; Start-Sleep 12; Shot "$tag-pedido-sem-resposta"
    Keys 0x25; Start-Sleep 1; Keys 0x0D
    Start-Sleep 3; Say "consent after yes: $(Consent)"; Shot "$tag-depois-do-sim"; $n = Notepad "Ditado: "; Keys 0x11, 0x23
  }
  Keys 0x11, 0x20; Start-Sleep 4; Shot "$tag-ouvindo"
  $s = New-Object Media.SoundPlayer "$env:RUNNER_TEMP\fala.wav"; try { $s.PlaySync() } catch { Say "sound: $_" }; Start-Sleep 1; Shot "$tag-ouvindo2"
  Keys 0x11, 0x20
  Start-Sleep 30; Shot "$tag-ditado"; Keys 0x11, 0x41; Start-Sleep 1; Keys 0x11, 0x43; Start-Sleep 1; $t = [Windows.Forms.Clipboard]::GetText()
  Say "Notepad now has: $t"; Modules "stt"; Report; History
  Say "microphone consent:"; Get-ChildItem HKCU:\SOFTWARE\Microsoft\Windows\CurrentVersion\CapabilityAccessManager\ConsentStore\microphone -Recurse | ForEach-Object { "      $($_.PSChildName) = $($_.GetValue('Value')) used $($_.GetValue('LastUsedTimeStart'))" } | Out-Host
}
function TryStartup {
  Head "StartupTask"
  Inside @'
[void][Windows.ApplicationModel.StartupTask,Windows.ApplicationModel,ContentType=WindowsRuntime]
Add-Type -AssemblyName System.Runtime.WindowsRuntime
$m=([System.WindowsRuntimeSystemExtensions].GetMethods()|?{$_.Name -eq "AsTask" -and $_.GetParameters().Count -eq 1 -and $_.GetParameters()[0].ParameterType.Name -eq 'IAsyncOperation`1'})[0]
function W($o,$t){ $k=$m.MakeGenericMethod($t).Invoke($null,@($o)); [void]$k.Wait(15000); $k.Result }
$t=W ([Windows.ApplicationModel.StartupTask]::GetAsync("audieLogin")) ([Windows.ApplicationModel.StartupTask])
"before: $($t.State)"
"asked: $(W ($t.RequestEnableAsync()) ([Windows.ApplicationModel.StartupTaskState]))"
"after: $($t.State)"
'@
  Get-ChildItem "HKCU:\Software\Classes\Local Settings\Software\Microsoft\Windows\CurrentVersion\AppModel\SystemAppData\$pfn" -EA SilentlyContinue | ForEach-Object { "      $($_.PSChildName): $(($_.Property | ForEach-Object { "$_=" + $_ }) -join ', ')"; $k = $_; $_.Property | ForEach-Object { "         $_ = $($k.GetValue($_))" } } | Out-Host
}
function RemoveMsix { Head "remove the MSIX"; StopApp; Get-AppxPackage $NAME | Remove-AppxPackage; Start-Sleep 5; Say "left: $(@(Get-AppxPackage $NAME).Count); Packages folder there: $(Test-Path "$env:LOCALAPPDATA\Packages\$pfn")" }

Get-CimInstance Win32_OperatingSystem | ForEach-Object { Say "$($_.Caption) $($_.Version) $($_.OSArchitecture)" }
Say "UAC EnableLUA $((Get-ItemProperty HKLM:\SOFTWARE\Microsoft\Windows\CurrentVersion\Policies\System).EnableLUA)"
setx WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS "--force-renderer-accessibility" | Out-Null; $env:WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS = "--force-renderer-accessibility"
Set-WinUserLanguageList pt-BR -Force; Set-Culture pt-BR; Set-WinHomeLocation 32
if ($Scene -eq "limpo" -and $env:ARCH -eq "arm64") { $t = Get-Date; Install-Language pt-BR -CopyToSettings -EA SilentlyContinue | Out-Null; Set-WinUILanguageOverride pt-BR; Set-ItemProperty "HKCU:\Control Panel\Desktop" PreferredUILanguages @("pt-BR") -Type MultiString; Say "language pack: $([int]((Get-Date)-$t).TotalSeconds) s" }
Stop-Process -Name explorer -Force -EA SilentlyContinue; Start-Sleep 5; Get-Process explorer -EA SilentlyContinue | Stop-Process -Force; User "explorer.exe"; Start-Sleep 10; Get-Process explorer | ForEach-Object { Say "explorer $([W]::Level($_.Id))" }
New-Item HKCU:\Software\Microsoft\Windows\CurrentVersion\Run -Force -EA SilentlyContinue | Out-Null
# The crate writes for the whole machine when it may, and a person may not. Here everybody may.
$k = [Microsoft.Win32.Registry]::LocalMachine.OpenSubKey("SOFTWARE\Microsoft\Windows\CurrentVersion\Run", "ReadWriteSubTree", "ChangePermissions,ReadPermissions"); $acl = $k.GetAccessControl(); $acl.AddAccessRule((New-Object Security.AccessControl.RegistryAccessRule "$env:USERDOMAIN\$env:USERNAME", "SetValue,CreateSubKey", "Deny")); $k.SetAccessControl($acl); [W]::HideConsoles()
Get-Process WWAHost, UserOOBEBroker, WebExperienceHostApp -EA SilentlyContinue | Stop-Process -Force
$setup = (Get-ChildItem pkg/*setup.exe).FullName

switch ($Scene) {
  "migra" {
    Head "a normal install, used before"
    InstallNormal $setup; Settings (Json "downloads" "true" "false" "true")
    User "$NORMAL\fazer-ai-audie.exe"; Start-Sleep 15; Report
    Click "^Baixar" | Out-Null; WaitModel "canora-portuguese"; Shot "0-normal"; StopApp
    Settings (Json "finished" "true" "false" "true"); User "$NORMAL\fazer-ai-audie.exe"; Start-Sleep 12; Report; TryRead "0-normal"; RunKey "normal app"; Tree "after the normal app"
    Pack $NORMAL "1.6.1.0"; InstallMsix
    Head "open the MSIX with the normal one running"; OpenMsix 10; StopApp
    Head "open the MSIX alone"; OpenMsix; Screen; Shot "1-msix"; RunKey "after the MSIX"
    TryRead "2-msix"
    Head "download inside the package"; StopApp; Settings (Json "downloads" "false" "true" "true"); OpenMsix 12; Click "^Baixar" | Out-Null; WaitModel "parakeet-ultra"; StopApp
    Settings (Json "finished"); OpenMsix 10; Tree "after the MSIX"; RunKey "launchAtLogin turned off in the MSIX"
    Head "back to the normal app"; StopApp; User "$NORMAL\fazer-ai-audie.exe"; Start-Sleep 12; Report; Click "^Hist" | Out-Null; Start-Sleep 3; Screen; Shot "4-volta-normal"; StopApp
    OpenMsix 12; TryDictate "5-msix"
    RemoveMsix; Tree "after removing the MSIX"
  }
  { $_ -in "limpo", "livre" } {
    InstallNormal $setup; Pack $NORMAL "1.6.1.0" -Free:($Scene -eq "livre")
    $u = Start-Process "$NORMAL\uninstall.exe" -ArgumentList /S -Wait -PassThru; Start-Sleep 5; Say "normal app there: $(Test-Path "$NORMAL\fazer-ai-audie.exe")"
    InstallMsix; Head "first opening"; OpenMsix; Screen; Shot "1-primeira"; Tree "first opening"
    StopApp; Settings (Json "downloads" "true" "true" "true"); OpenMsix 12; Click "^Baixar e" | Out-Null; WaitModel "canora-portuguese"; WaitModel "parakeet-ultra"; Shot "2-baixados"; StopApp
    Settings (Json "finished" "true" "true" "true"); OpenMsix; RunKey "launchAtLogin on"
    TryRead "3"
    StopApp; OpenMsix 12; Click "^Sobre" | Out-Null; Start-Sleep 2; Click "^Procurar agora" | Out-Null; Start-Sleep 8; Screen; Shot "5-sobre"
    foreach ($w in "licen", "Registros") { Say "open: $w"; $o = @(); foreach ($p in (Get-Process fazer-ai-audie)) { $c = New-Object Windows.Automation.PropertyCondition ([Windows.Automation.AutomationElement]::ProcessIdProperty), $p.Id; foreach ($x in [Windows.Automation.AutomationElement]::RootElement.FindAll("Children", $c)) { $o += @($x.FindAll("Descendants", (New-Object Windows.Automation.PropertyCondition ([Windows.Automation.AutomationElement]::ControlTypeProperty), ([Windows.Automation.ControlType]::Button)))) } }; $o = @($o | Where-Object { $_.Current.Name -match "Abrir|$w" }); Say "buttons: $(($o | ForEach-Object { $_.Current.Name }) -join ' ; ')"; $b = if ($w -eq "licen") { $o | Where-Object { $_.Current.Name -match "licen" } | Select-Object -First 1 } else { $o | Where-Object { $_.Current.Name -match "Registros" } | Select-Object -First 1 }; if (-not $b) { $b = $o[$(if ($w -eq "licen") { -2 } else { -1 })] }; if ($b) { $b.GetCurrentPattern([Windows.Automation.InvokePattern]::Pattern).Invoke(); Start-Sleep 6; Shot "6-abrir-$w" } }
    TryStartup
    Head "start the program by its path, as Run does"; StopApp
    User "$where\fazer-ai-audie.exe" "--hidden"; Start-Sleep 12; Report
    Head "write in the folder of the package"; try { [IO.File]::WriteAllText("$where\x.txt", "x"); Say "written" } catch { Say "refused: $($_.Exception.InnerException.Message)" }
    StopApp; OpenMsix 12; TryDictate "7"
    Tree "all used"; Logs; RemoveMsix; Tree "after removing the MSIX"; RunKey "after removing"
  }
  "atualiza" {
    InstallNormal (Get-ChildItem old/*setup.exe).FullName; Pack $NORMAL "1.5.1.0"
    Start-Process "$NORMAL\uninstall.exe" -ArgumentList /S -Wait; Start-Sleep 5; Remove-Item $ROAM, $LOC -Recurse -Force -EA SilentlyContinue
    InstallMsix; Settings (Json "finished"); OpenMsix 25; Shot "1-antes"
    Click "^(Sobre|About)" 60 | Out-Null; Start-Sleep 5; Screen; Shot "2-sobre"
    Click "^(Instalar e reabrir|Install and reopen)" 60 | Out-Null
    foreach ($i in 1..12) { Start-Sleep 5; Report }; Shot "3-depois"; Screen
    Say "package version: $((Get-AppxPackage $NAME).Version)"
    Say "normal copy outside: $(Test-Path "$NORMAL\fazer-ai-audie.exe") $((Get-Item "$NORMAL\fazer-ai-audie.exe" -EA SilentlyContinue).VersionInfo.FileVersion)"
    Say "normal copy inside the package's own folder: $(Test-Path "$(Cache)\Local\fazer.ai audie\fazer-ai-audie.exe")"
    Get-ItemProperty HKCU:\Software\Microsoft\Windows\CurrentVersion\Uninstall\* -EA SilentlyContinue | Where-Object DisplayName -like "*audie*" | ForEach-Object { Say "uninstall entry outside: $($_.DisplayName) $($_.DisplayVersion)" }
    Get-ChildItem "$env:APPDATA\Microsoft\Windows\Start Menu\Programs", "$(Cache)\Roaming" -Recurse -Filter *.lnk -EA SilentlyContinue | Where-Object Name -match audie | ForEach-Object { Say "shortcut $($_.FullName)" }
    StopApp; OpenMsix 15; Tree "end"; Logs
  }
  "lendo" {
    $id = "FazerAI.audie"; $script:NAME = $id; $NAME = $id
    $made = Get-Item "store\*.msix"; $script:msix = "$root\$($made.Name)"; Copy-Item $made.FullName $script:msix
    $c = New-SelfSignedCertificate -Type Custom -Subject "CN=00000000-0000-0000-0000-000000000000" -KeyUsage DigitalSignature -CertStoreLocation Cert:\CurrentUser\My -TextExtension "2.5.29.37={text}1.3.6.1.5.5.7.3.3", "2.5.29.19={text}"; Export-Certificate -Cert $c -FilePath "$env:RUNNER_TEMP\c.cer" | Out-Null; foreach ($s in "TrustedPeople", "Root") { Import-Certificate -FilePath "$env:RUNNER_TEMP\c.cer" -CertStoreLocation "Cert:\LocalMachine\$s" | Out-Null }
    & (KitTool signtool.exe) sign /fd SHA256 /sha1 $c.Thumbprint $script:msix 2>&1 | Out-Host
    function Fresh { InstallMsix; OpenMsix 12; StopApp; Settings (Json "downloads" "true" "true"); OpenMsix 12; Click "^Baixar e" | Out-Null; WaitModel "canora-portuguese"; WaitModel "parakeet-ultra"; StopApp; Settings (Json "finished"); OpenMsix; Say "consent of a fresh copy: $(Consent)" }
    function Asking { $n = 0; foreach ($w in [Windows.Automation.AutomationElement]::RootElement.FindAll("Children", [Windows.Automation.Condition]::TrueCondition)) { try { $all = @($w.FindAll("Descendants", [Windows.Automation.Condition]::TrueCondition) | ForEach-Object { $_.Current.Name }); if (($all -join " ") -match "microphone|microfone" -and $all -match "^(Yes|Sim|Allow|Permitir)$" -and $w.Current.Name -notmatch "audie$") { $n++; Say "question: [$($w.Current.ClassName)] $($w.Current.Name) | $(($all | Where-Object { $_ }) -join ' ; ')" } } catch {} }; Say "questions on screen: $n" }
    function Answer($re) { foreach ($e in [Windows.Automation.AutomationElement]::RootElement.FindAll("Descendants", (New-Object Windows.Automation.PropertyCondition ([Windows.Automation.AutomationElement]::ControlTypeProperty), ([Windows.Automation.ControlType]::Button)))) { try { if ($e.Current.Name -match $re) { $p = [Diagnostics.Process]::GetProcessById($e.Current.ProcessId).ProcessName; if ($p -match "audie|webview") { continue }; $e.GetCurrentPattern([Windows.Automation.InvokePattern]::Pattern).Invoke(); Say "answered $($e.Current.Name) in $p"; return } } catch {} }; Say "no button $re, using the keyboard"; if ($re -match "Sim") { Keys 0x25; Start-Sleep 1 }; Keys 0x0D }
    Head "dictating while a text is read, with the question never answered"
    Fresh; $n = Notepad ("O relógio da cozinha parou às três e quinze, e ninguém percebeu. " * 12); Keys 0x11, 0x41; Start-Sleep 1
    Keys 0x11, 0x10, 0x53; Start-Sleep 15; Shot "1-lendo"; Say "reading: $(@(Apps | Where-Object { $_.CommandLine -match 'worker=tts' }).Count) worker, consent $(Consent)"
    Keys 0x11, 0x20; Start-Sleep 4; Asking; Shot "2-pergunta"; Start-Sleep 16; Asking; Shot "3-20s"; Screen
    Answer "^(Sim|Yes|Allow|Permitir)$"; Start-Sleep 3; Say "consent after yes: $(Consent)"; Shot "4-sim"
    Notepad "Ditado: " | Out-Null; Keys 0x11, 0x20; Start-Sleep 5; Shot "5-ditando"; Say "microphone used: $((Get-Item "HKCU:\SOFTWARE\Microsoft\Windows\CurrentVersion\CapabilityAccessManager\ConsentStore\microphone\$($script:pfn)").GetValue('LastUsedTimeStart'))"; Keys 0x11, 0x20; Start-Sleep 5; Logs
  }
  "store" {
    $id = "FazerAI.audie"; $script:NAME = $id; $NAME = $id
    $made = Get-Item "store\*.msix"; $script:msix = "$root\$($made.Name)"; Copy-Item $made.FullName $script:msix
    $pub = "CN=00000000-0000-0000-0000-000000000000"
    $c = New-SelfSignedCertificate -Type Custom -Subject $pub -KeyUsage DigitalSignature -CertStoreLocation Cert:\CurrentUser\My -TextExtension "2.5.29.37={text}1.3.6.1.5.5.7.3.3", "2.5.29.19={text}"; Export-Certificate -Cert $c -FilePath "$env:RUNNER_TEMP\c.cer" | Out-Null; foreach ($s in "TrustedPeople", "Root") { Import-Certificate -FilePath "$env:RUNNER_TEMP\c.cer" -CertStoreLocation "Cert:\LocalMachine\$s" | Out-Null }
    & (KitTool signtool.exe) sign /fd SHA256 /sha1 $c.Thumbprint $script:msix 2>&1 | Out-Host
    InstallMsix
    $mic = "HKCU:\SOFTWARE\Microsoft\Windows\CurrentVersion\CapabilityAccessManager\ConsentStore\microphone"
    $task = "HKCU:\Software\Classes\Local Settings\Software\Microsoft\Windows\CurrentVersion\AppModel\SystemAppData\$pfn\audieLogin"
    function Task { $v = (Get-ItemProperty $task -EA SilentlyContinue).State; "startup task state: $v (0 off, 1 off by the person, 2 on)" }
    function Mic($v) { New-Item "$mic\$pfn" -Force -EA SilentlyContinue | Out-Null; Set-ItemProperty "$mic\$pfn" Value $v; Say "consent of the app now: $(Consent)" }
    function Others($v) { New-Item "$mic\NonPackaged" -Force -EA SilentlyContinue | Out-Null; Set-ItemProperty "$mic\NonPackaged" Value $v; Say "consent of desktop apps now: $v" }
    # The question is of another process, so it is looked for on the whole screen.
    function Asking { $n = 0; foreach ($w in [Windows.Automation.AutomationElement]::RootElement.FindAll("Children", [Windows.Automation.Condition]::TrueCondition)) { try { $all = @($w.FindAll("Descendants", [Windows.Automation.Condition]::TrueCondition) | ForEach-Object { $_.Current.Name }); if (($all -join " ") -match "microphone|microfone" -and $all -match "^(Yes|Sim|Allow|Permitir)$" -and $w.Current.Name -notmatch "audie$") { $n++; Say "question: [$($w.Current.ClassName)] $($w.Current.Name) | $(($all | Where-Object { $_ }) -join ' ; ')" } } catch {} }; Say "questions on screen: $n" }
    function Answer($re) { foreach ($e in [Windows.Automation.AutomationElement]::RootElement.FindAll("Descendants", (New-Object Windows.Automation.PropertyCondition ([Windows.Automation.AutomationElement]::ControlTypeProperty), ([Windows.Automation.ControlType]::Button)))) { try { if ($e.Current.Name -match $re) { $p = [Diagnostics.Process]::GetProcessById($e.Current.ProcessId).ProcessName; if ($p -match "audie|webview") { continue }; $e.GetCurrentPattern([Windows.Automation.InvokePattern]::Pattern).Invoke(); Say "answered $($e.Current.Name) in $p"; return } } catch {} }; Say "no button $re, using the keyboard"; if ($re -match "Sim") { Keys 0x25; Start-Sleep 1 }; Keys 0x0D }
    function Folders { $s = New-Object -ComObject Shell.Application; @($s.Windows()) | ForEach-Object { Say "folder open: $($_.LocationURL) exists $(Test-Path ([uri]$_.LocationURL).LocalPath)" } }
    function SettingsWindow { foreach ($w in [Windows.Automation.AutomationElement]::RootElement.FindAll("Children", [Windows.Automation.Condition]::TrueCondition)) { if ($w.Current.ClassName -match "ApplicationFrameWindow") { $t = @($w.FindAll("Descendants", [Windows.Automation.Condition]::TrueCondition) | ForEach-Object { $_.Current.Name } | Where-Object { $_ } | Select-Object -First 45); Say "window $($w.Current.Name): $($t -join ' ; ')" } }; Get-Process SystemSettings -EA SilentlyContinue | Stop-Process -Force }

    Head "first steps: the question of Windows, answered late with yes"
    OpenMsix 12; StopApp; Settings (Json "permissions" "true" "true"); OpenMsix; Say "consent: $(Consent)"; Screen; Shot "a1-antes"
    Click "^Permitir" | Out-Null; Start-Sleep 4; Asking; Shot "a2-pergunta"; Click "^Permitir" | Out-Null; Start-Sleep 20; Asking; Screen; Shot "a3-20s"
    Answer "^(Sim|Yes|Allow|Permitir)$"; Start-Sleep 5; Say "consent: $(Consent)"; Screen; Shot "a4-sim"

    Head "About and the folder of the records"
    StopApp; Settings (Json "finished"); OpenMsix; Click "^Sobre" | Out-Null; Start-Sleep 3; Screen; Shot "b1-sobre"
    $o = @(); foreach ($p in (Get-Process fazer-ai-audie)) { $c = New-Object Windows.Automation.PropertyCondition ([Windows.Automation.AutomationElement]::ProcessIdProperty), $p.Id; foreach ($x in [Windows.Automation.AutomationElement]::RootElement.FindAll("Children", $c)) { $o += @($x.FindAll("Descendants", (New-Object Windows.Automation.PropertyCondition ([Windows.Automation.AutomationElement]::ControlTypeProperty), ([Windows.Automation.ControlType]::Button))) | Where-Object { $_.Current.Name -match "Abrir" }) } }
    $o[-1].GetCurrentPattern([Windows.Automation.InvokePattern]::Pattern).Invoke(); Start-Sleep 8; Folders; Shot "b2-registros"

    Head "opening with Windows"
    Say (Task); Click "^Geral" | Out-Null; Start-Sleep 2; Click "^Abrir ao entrar" | Out-Null; Start-Sleep 4; Say "after the switch: $(Task)"; Shot "c1-ligado"
    Settings-Now
    Say "the person turns it off in Windows"; Set-ItemProperty $task State 1; StopApp; OpenMsix; Click "^Geral" | Out-Null; Start-Sleep 3; Screen; Shot "c2-desligado-no-windows"; Say (Task)
    Click "^Abrir configura" | Out-Null; Start-Sleep 8; Shot "c3-configuracoes"; SettingsWindow
    Say "and on again there"; Set-ItemProperty $task State 2; StopApp; OpenMsix; Click "^Geral" | Out-Null; Start-Sleep 3; Screen; Shot "c4-de-volta"; Say (Task)
    Say "on in Windows with the settings of the app saying no"; StopApp; Settings (Json "finished"); OpenMsix; Settings-Now; Say (Task)
    Say "Run key"; (Get-Item HKCU:\Software\Microsoft\Windows\CurrentVersion\Run).Property | Out-Host
    Click "^Geral" | Out-Null; Start-Sleep 2; Click "^Abrir ao entrar" | Out-Null; Start-Sleep 4; Say "after turning it off: $(Task)"; Settings-Now

    Head "reading and the first dictation"
    StopApp; Settings (Json "downloads" "true" "true"); OpenMsix 12; Click "^Baixar e" | Out-Null; WaitModel "canora-portuguese"; WaitModel "parakeet-ultra"; StopApp
    Settings (Json "finished"); OpenMsix; TryRead "d0"
    StopApp; Mic "Prompt"; OpenMsix; $n = Notepad "Ditado: "; Keys 0x11, 0x23
    Keys 0x11, 0x20; Start-Sleep 4; Asking; Shot "d1-pergunta"; Start-Sleep 18; Asking; Screen; Shot "d2-20s"
    Keys 0x11, 0x20; Start-Sleep 2; Keys 0x11, 0x20; Start-Sleep 15; Asking; Shot "d3-de-novo"
    Answer "^(Não|No|Don.t allow|Não permitir)$"; Start-Sleep 1; Shot "d4-nao"; Start-Sleep 3; Say "consent: $(Consent)"; Screen
    OpenMsix 6; Screen; Shot "d5-janela"
    Head "after the no: only the switch of the app counts"
    Others "Allow"; Notepad "Ditado: " | Out-Null; Keys 0x11, 0x20; Start-Sleep 5; Screen; Shot "e1-negado"; Click "^Continuar" 5 | Out-Null; Start-Sleep 2; Screen; Click "^Permitir" 10 | Out-Null; Start-Sleep 8; Shot "e2-configuracoes"; SettingsWindow
    Others "Deny"; Mic "Allow"; Start-Sleep 4; Screen; StopApp; Settings (Json "finished"); OpenMsix; TryDictate "e3"
    Head "yes at the first dictation"
    StopApp; Mic "Prompt"; OpenMsix; TryDictate "f"
    Logs; RemoveMsix

    Head "the normal app, as before"
    Others "Allow"; Remove-Item $ROAM, $LOC -Recurse -Force -EA SilentlyContinue; $script:pfn = $null
    InstallNormal $setup; Settings (Json "permissions" "true" "true" "true"); User "$NORMAL\fazer-ai-audie.exe"; Start-Sleep 15; Screen; Shot "g1"; StopApp
    Settings (Json "finished" "true" "true" "true"); User "$NORMAL\fazer-ai-audie.exe"; Start-Sleep 12; Click "^Sobre" | Out-Null; Start-Sleep 3; Screen; Shot "g2"; Click "^Geral" | Out-Null; Start-Sleep 2; Screen; RunKey "normal"
    Click "^Abrir ao entrar" | Out-Null; Start-Sleep 3; RunKey "normal, turned off"; Logs
  }
  "store2" {
    $id = "FazerAI.audie"; $script:NAME = $id; $NAME = $id
    $made = Get-Item "store\*.msix"; $script:msix = "$root\$($made.Name)"; Copy-Item $made.FullName $script:msix
    $c = New-SelfSignedCertificate -Type Custom -Subject "CN=00000000-0000-0000-0000-000000000000" -KeyUsage DigitalSignature -CertStoreLocation Cert:\CurrentUser\My -TextExtension "2.5.29.37={text}1.3.6.1.5.5.7.3.3", "2.5.29.19={text}"; Export-Certificate -Cert $c -FilePath "$env:RUNNER_TEMP\c.cer" | Out-Null; foreach ($s in "TrustedPeople", "Root") { Import-Certificate -FilePath "$env:RUNNER_TEMP\c.cer" -CertStoreLocation "Cert:\LocalMachine\$s" | Out-Null }
    & (KitTool signtool.exe) sign /fd SHA256 /sha1 $c.Thumbprint $script:msix 2>&1 | Out-Host
    $mic = "HKCU:\SOFTWARE\Microsoft\Windows\CurrentVersion\CapabilityAccessManager\ConsentStore\microphone"
    function Others($v) { New-Item "$mic\NonPackaged" -Force -EA SilentlyContinue | Out-Null; Set-ItemProperty "$mic\NonPackaged" Value $v; Say "consent of desktop apps now: $v" }
    function Fresh { InstallMsix; OpenMsix 12; StopApp; Settings (Json "downloads" "true" "true"); OpenMsix 12; Click "^Baixar e" | Out-Null; WaitModel "canora-portuguese"; WaitModel "parakeet-ultra"; StopApp; Settings (Json "finished"); OpenMsix; Say "consent of a fresh copy: $(Consent)" }
    function Task { $v = (Get-ItemProperty "HKCU:\Software\Classes\Local Settings\Software\Microsoft\Windows\CurrentVersion\AppModel\SystemAppData\$pfn\audieLogin" -EA SilentlyContinue).State; "startup task state: $v (0 off, 1 off by the person, 2 on)" }

    Head "yes at the first dictation, and nothing changed by hand"
    Fresh; TryRead "a0"
    $w = Get-ChildItem "$(Cache)\Roaming\$APP" -Recurse -Filter *.wav | Sort-Object Length | Select-Object -Last 1; if ($w) { $script:wav = "$env:RUNNER_TEMP\voz.wav"; Copy-Item $w.FullName $script:wav }
    TryDictate "a"
    Others "Deny"; StopApp; OpenMsix; TryDictate "a-sem-apps-de-mesa"; Others "Allow"

    Head "the switch of opening with Windows"
    Click "^Geral" | Out-Null; Start-Sleep 2; Say (Task); Toggle "^Abrir ao entrar"; Settings-Now; Say (Task); Shot "b1"
    Toggle "^Abrir ao entrar"; Settings-Now; Say (Task); Shot "b2"
    Logs; RemoveMsix

    Head "no at the first dictation, and on again in the settings of Windows"
    Fresh; Notepad "Ditado: " | Out-Null; Keys 0x11, 0x20; Start-Sleep 14; Shot "c1"; Keys 0x0D; Start-Sleep 3; Say "consent after no: $(Consent)"; Screen; Shot "c2"
    Start-Process "ms-settings:privacy-microphone"; Start-Sleep 8; Toggle "^fazer.ai audie"; Shot "c3"; Say "consent: $(Consent)"; Get-Process SystemSettings -EA SilentlyContinue | Stop-Process -Force
    TryDictate "d"
    Logs; RemoveMsix

    Head "the normal app with the switch of the desktop apps off"
    $script:pfn = $null; Remove-Item $ROAM, $LOC -Recurse -Force -EA SilentlyContinue
    InstallNormal $setup; Settings (Json "downloads" "true" "true"); User "$NORMAL\fazer-ai-audie.exe"; Start-Sleep 12; Click "^Baixar e" | Out-Null; WaitModel "canora-portuguese"; WaitModel "parakeet-ultra"; StopApp; Settings (Json "finished"); User "$NORMAL\fazer-ai-audie.exe"; Start-Sleep 12
    TryDictate "e"
    RunKey "off"; Click "^Geral" | Out-Null; Start-Sleep 2; Toggle "^Abrir ao entrar"; RunKey "on"; Toggle "^Abrir ao entrar"; RunKey "off again"
    Others "Deny"; Notepad "Ditado: " | Out-Null; Keys 0x11, 0x20; Start-Sleep 6; Screen; Shot "e-negado"; Logs
  }
  "s128v" {
    $id = "FazerAI.audie"; $script:NAME = $id; $NAME = $id
    $made = Get-Item "store\*.msix"; $script:msix = "$root\$($made.Name)"; Copy-Item $made.FullName $script:msix
    $c = New-SelfSignedCertificate -Type Custom -Subject "CN=00000000-0000-0000-0000-000000000000" -KeyUsage DigitalSignature -CertStoreLocation Cert:\CurrentUser\My -TextExtension "2.5.29.37={text}1.3.6.1.5.5.7.3.3", "2.5.29.19={text}"; Export-Certificate -Cert $c -FilePath "$env:RUNNER_TEMP\c.cer" | Out-Null; foreach ($s in "TrustedPeople", "Root") { Import-Certificate -FilePath "$env:RUNNER_TEMP\c.cer" -CertStoreLocation "Cert:\LocalMachine\$s" | Out-Null }
    & (KitTool signtool.exe) sign /fd SHA256 /sha1 $c.Thumbprint $script:msix 2>&1 | Out-Host
    $mic = "HKCU:\SOFTWARE\Microsoft\Windows\CurrentVersion\CapabilityAccessManager\ConsentStore\microphone"
    function Mic($v) { if (-not (Test-Path "$mic\$pfn")) { New-Item "$mic\$pfn" -Force | Out-Null }; Set-ItemProperty "$mic\$pfn" Value $v; Say "consent of the app now: $(Consent)" }
    function State($t) { $u = @(Get-ChildItem $mic -Recurse -EA SilentlyContinue | ForEach-Object { "$($_.PSChildName)=$($_.GetValue('Value')) used $($_.GetValue('LastUsedTimeStart'))/$($_.GetValue('LastUsedTimeStop'))" }); Say "$t | general $((Get-ItemProperty $mic).Value) | $($u -join ' | ')"; Say "app processes: $((Apps | ForEach-Object { $_.ProcessId }) -join ',')" }
    function OpenIt { if ($script:pfn) { OpenMsix 18 } else { User "$NORMAL\fazer-ai-audie.exe"; Start-Sleep 18 } }
    function ReadPerm($tag) { StopApp; Settings (Json "permissions"); OpenIt; Shot "$tag-estado"; State "$tag before reading"; Screen }
    function Press($tag) { StopApp; Settings (Json "finished"); OpenIt; Notepad "Ditado: " | Out-Null; Keys 0x11, 0x20; Start-Sleep -Milliseconds 700; Shot "$tag-0"; Start-Sleep 1; Shot "$tag-1"; Start-Sleep 2; Shot "$tag-3"; State "$tag after the shortcut" ; Screen }

    Head "P1 first dictation, yes after more than 20 s"
    InstallMsix; OpenMsix 12; StopApp; Settings (Json "downloads"); OpenMsix 12; Click "^Baixar e" | Out-Null; WaitModel "canora-portuguese"; WaitModel "parakeet-ultra"; StopApp; Settings (Json "finished"); OpenMsix 18; State "P1 fresh"
    Notepad "Ditado: " | Out-Null; State "P1 before the shortcut"; Shot "p1-antes"; Keys 0x11, 0x20; Say "shortcut pressed"
    Start-Sleep 4; Shot "p1-04s"; Start-Sleep 8; Shot "p1-12s"; Start-Sleep 12; Shot "p1-24s"; State "P1 24 s with the question open"
    Keys 0x25; Start-Sleep 1; Keys 0x0D; Say "answered yes with the keyboard"
    foreach ($i in 1, 3, 6, 10) { Start-Sleep $(if ($i -eq 1) { 1 } elseif ($i -eq 3) { 2 } elseif ($i -eq 6) { 3 } else { 4 }); Shot "p1-sim-$i"; State "P1 $i s after yes, nothing pressed" }
    Notepad "Ditado: " | Out-Null; Keys 0x11, 0x20; Say "shortcut pressed again"; Start-Sleep 1; Shot "p1-novo-1"; Start-Sleep 3; Shot "p1-novo-4"; State "P1 after the new press"; Keys 0x11, 0x20; Start-Sleep 4

    Head "P2 app off, desktop apps on, before opening"
    StopApp; Mic "Deny"; Others2 "Allow"; Press "p2"; ReadPerm "p2"
    Head "P2b app on again with the app open"
    Mic "Allow"; Start-Sleep 5; Shot "p2-religado"; State "P2b"; Screen
    Head "P3 app on, desktop apps off, before opening"
    StopApp; Mic "Allow"; Others2 "Deny"; ReadPerm "p3"; Press "p3"
    Logs; RemoveMsix

    Head "P4 the normal app"
    $script:pfn = $null; Remove-Item $ROAM, $LOC -Recurse -Force -EA SilentlyContinue; Others2 "Allow"
    InstallNormal $setup; Settings (Json "downloads"); OpenIt; Click "^Baixar e" | Out-Null; WaitModel "canora-portuguese"; WaitModel "parakeet-ultra"
    ReadPerm "p4-allow"; Press "p4-allow"
    StopApp; Others2 "Deny"; ReadPerm "p4-deny"; Press "p4-deny"; Logs
  }
  "s127" {
    $id = "FazerAI.audie"; $script:NAME = $id; $NAME = $id
    setx WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS "--force-renderer-accessibility --remote-debugging-port=9222 --remote-allow-origins=*" | Out-Null
    foreach ($h in "HKLM:", "HKCU:") { New-Item "$h\SOFTWARE\Policies\Microsoft\Edge\WebView2\AdditionalBrowserArguments" -Force | Out-Null; Set-ItemProperty "$h\SOFTWARE\Policies\Microsoft\Edge\WebView2\AdditionalBrowserArguments" -Name "*" -Value "--remote-debugging-port=9222 --remote-allow-origins=*" }
    function Call($t, $e) { Say "$t = $(node "$root\msix\cdp.mjs" $e)" }
    function Older($exe) { $b = [IO.File]::ReadAllBytes($exe); $t = [Text.Encoding]::GetEncoding(28591).GetString($b); $n = ([regex]::Matches($t, "0\.6\.1")).Count; [IO.File]::WriteAllBytes($exe, [Text.Encoding]::GetEncoding(28591).GetBytes($t.Replace("0.6.1", "0.6.0"))); Say "made older in $n places: $exe" }
    function Windows-Of { $n = 0; foreach ($p in (Get-Process fazer-ai-audie -EA SilentlyContinue)) { $c = New-Object Windows.Automation.PropertyCondition ([Windows.Automation.AutomationElement]::ProcessIdProperty), $p.Id; foreach ($w in [Windows.Automation.AutomationElement]::RootElement.FindAll("Children", $c)) { if (-not $w.Current.IsOffscreen -and $w.Current.BoundingRectangle.Width -gt 200) { $n++; Say "window: $($w.Current.Name) $($w.Current.BoundingRectangle)" } } }; Say "windows of the settings on screen: $n, processes alive: $(@(Apps).Count)" }
    function Block($on) { $h = "$env:SystemRoot\System32\drivers\etc\hosts"; if ($on) { Add-Content $h "`r`n127.0.0.1 github.com`r`n" } else { [IO.File]::WriteAllText($h, ((Get-Content $h) -notmatch "github.com" -join "`r`n")) }; ipconfig /flushdns | Out-Null; Say "github.com blocked: $on" }
    function Shell-Folders { $s = New-Object -ComObject Shell.Application; @($s.Windows()) | Where-Object { $_.LocationURL } | ForEach-Object { $f = ([uri]$_.LocationURL).LocalPath; Say "folder open: $f, exists $(Test-Path $f)"; Get-ChildItem $f -EA SilentlyContinue | ForEach-Object { "      $($_.Name) $($_.Length) written $($_.LastWriteTime.ToString('HH:mm:ss')), last line: $(Get-Content $_.FullName -Tail 1)" } | Out-Host; $_.Quit() } }
    function Task { $v = (Get-ItemProperty "HKCU:\Software\Classes\Local Settings\Software\Microsoft\Windows\CurrentVersion\AppModel\SystemAppData\$pfn\audieLogin" -EA SilentlyContinue).State; "startup task state: $v (0 off, 1 off by the person, 2 on)" }
    $logs = 'window.__TAURI_INTERNALS__.invoke("page_open", { page: "logs" })'

    Head "s15, s11, s12: the normal app, one version older than the published one"
    InstallNormal $setup; Older "$NORMAL\fazer-ai-audie.exe"; Settings (Json "finished" "true" "true" "true"); User "$NORMAL\fazer-ai-audie.exe"; Start-Sleep 25; Get-CimInstance Win32_Process -Filter "Name='msedgewebview2.exe'" | Where-Object { $_.CommandLine -notmatch "--type=" } | ForEach-Object { Say "browser: $($_.CommandLine)" }
    RunKey "on"; Call "version and place" 'window.__TAURI_INTERNALS__.invoke("app_info")'; Call "update state" 'window.__TAURI_INTERNALS__.invoke("update_state")'; Call "open the records" $logs; Start-Sleep 5; Shell-Folders
    StopApp; User "$NORMAL\fazer-ai-audie.exe" "--hidden"; Start-Sleep 20; Windows-Of; StopApp
    Settings (Json "finished"); User "$NORMAL\fazer-ai-audie.exe"; Start-Sleep 15; RunKey "off"; StopApp
    Block $true; Settings (Json "finished"); User "$NORMAL\fazer-ai-audie.exe"; Start-Sleep 60; Say "control, looks for updates with github.com blocked:"; Get-ChildItem "$LOC\logs" | Get-Content -Encoding UTF8 | Out-Host; StopApp

    Head "s11, s12: the package, one version older too, with the normal app still there (s14)"
    $made = Get-Item "store\*.msix"; $x = "$env:RUNNER_TEMP\older"; & (KitTool makeappx.exe) unpack /p $made.FullName /d $x /o /nv | Select-Object -Last 1 | Out-Host; Remove-Item "$x\AppxBlockMap.xml", "$x\AppxSignature.p7x", "$x\``[Content_Types``].xml" -Force -EA SilentlyContinue; Older "$x\fazer-ai-audie.exe"
    $script:msix = "$root\older.msix"; & (KitTool makeappx.exe) pack /d $x /p $script:msix /o /nv | Select-Object -Last 1 | Out-Host
    $c = New-SelfSignedCertificate -Type Custom -Subject "CN=00000000-0000-0000-0000-000000000000" -KeyUsage DigitalSignature -CertStoreLocation Cert:\CurrentUser\My -TextExtension "2.5.29.37={text}1.3.6.1.5.5.7.3.3", "2.5.29.19={text}"; Export-Certificate -Cert $c -FilePath "$env:RUNNER_TEMP\c.cer" | Out-Null; foreach ($s in "TrustedPeople", "Root") { Import-Certificate -FilePath "$env:RUNNER_TEMP\c.cer" -CertStoreLocation "Cert:\LocalMachine\$s" | Out-Null }
    & (KitTool signtool.exe) sign /fd SHA256 /sha1 $c.Thumbprint $script:msix 2>&1 | Select-Object -Last 2 | Out-Host
    InstallMsix; OpenMsix 65; Say "manifest installed:"; Select-String -Path "$($script:where)\AppxManifest.xml" -Pattern "StartupTask|startupTask" | ForEach-Object { "      $($_.Line.Trim())" } | Out-Host; Say (Task)
    Say "github.com still blocked, after 65 s:"; Say "records, outside and in the package:"; foreach ($d in "$LOC\logs", "$(Cache)\Local\$APP\logs") { Say "$d there: $(Test-Path $d)"; if (Test-Path $d) { Get-ChildItem $d | Get-Content -Encoding UTF8 -Tail 12 | Out-Host } }
    Call "open the records (s14)" $logs; Start-Sleep 5; Shell-Folders; StopApp
    Block $false; RunKey "with the package"; $u = Get-ChildItem $NORMAL -Filter unins*.exe | Select-Object -First 1; Start-Process $u.FullName /S -Wait; Start-Sleep 5; Remove-Item $ROAM, $LOC -Recurse -Force -EA SilentlyContinue; Say "normal app there: $(Test-Path "$NORMAL\fazer-ai-audie.exe")"

    Head "s12, s13: the package alone, with a newer version published"
    OpenMsix 65; Call "version and place" 'window.__TAURI_INTERNALS__.invoke("app_info")'; Call "update state after 65 s" 'window.__TAURI_INTERNALS__.invoke("update_state")'; Call "check" 'window.__TAURI_INTERNALS__.invoke("update_check")'; Start-Sleep 10; Call "state after check" 'window.__TAURI_INTERNALS__.invoke("update_state")'; Call "install" 'window.__TAURI_INTERNALS__.invoke("update_install")'; Start-Sleep 20; Call "state after install" 'window.__TAURI_INTERNALS__.invoke("update_state")'
    Call "open the records (s13)" $logs; Start-Sleep 5; Shell-Folders; Say "folder of the normal app there: $(Test-Path $LOC)"
    Say "copies outside the package: $(@(Get-ChildItem $env:LOCALAPPDATA, $env:ProgramFiles, ${env:ProgramFiles(x86)} -Recurse -Filter fazer-ai-audie.exe -EA SilentlyContinue | Where-Object { $_.FullName -notmatch 'WindowsApps' }).Count), entries of an installer: $(@(Get-ItemProperty HKCU:\Software\Microsoft\Windows\CurrentVersion\Uninstall\*, HKLM:\Software\Microsoft\Windows\CurrentVersion\Uninstall\* -EA SilentlyContinue | Where-Object DisplayName -match audie).Count)"

    Head "s6: on, open again, off"
    Say (Task); StopApp; Settings (Json "finished" "true" "true" "true"); OpenMsix; Say (Task); StopApp; OpenMsix; Say (Task); Call "blocked" 'window.__TAURI_INTERNALS__.invoke("login_blocked")'; Click "^Geral" | Out-Null; Start-Sleep 2; Toggle "^Abrir ao entrar"; Settings-Now; Say (Task); Toggle "^Abrir ao entrar"; Settings-Now; Say (Task)
    Head "s7: off by the person, twice"
    foreach ($i in 1, 2) { Set-ItemProperty "HKCU:\Software\Classes\Local Settings\Software\Microsoft\Windows\CurrentVersion\AppModel\SystemAppData\$pfn\audieLogin" State 1; StopApp; OpenMsix; Say (Task); Settings-Now; Call "blocked" 'window.__TAURI_INTERNALS__.invoke("login_blocked")' }
    Head "s9: as the task opens it, and then as a person does"
    StopApp; Invoke-CommandInDesktopPackage -PackageFamilyName $pfn -AppId audie -Command "$($script:where)\fazer-ai-audie.exe" -Args "--hidden"; Start-Sleep 20; Report; Windows-Of; Shot "s9-tarefa"; StopApp; OpenMsix; Windows-Of; Shot "s9-pessoa"
    Logs
  }
  "s12" {
    $id = "FazerAI.audie"; $script:NAME = $id; $NAME = $id
    foreach ($h in "HKLM:", "HKCU:") { New-Item "$h\SOFTWARE\Policies\Microsoft\Edge\WebView2\AdditionalBrowserArguments" -Force | Out-Null; Set-ItemProperty "$h\SOFTWARE\Policies\Microsoft\Edge\WebView2\AdditionalBrowserArguments" -Name "*" -Value "--remote-debugging-port=9222 --remote-allow-origins=*" }
    function Call($t, $e) { $env:EXPR = $e; Say "$t = $(node "$root\msix\cdp.mjs")" }
    Add-Type -TypeDefinition @"
using System; using System.Text; using System.Collections.Generic; using System.Runtime.InteropServices;
public static class T {
 [DllImport("user32.dll",CharSet=CharSet.Unicode)] static extern IntPtr FindWindowExW(IntPtr p, IntPtr a, string c, string t);
 [DllImport("user32.dll")] static extern uint GetWindowThreadProcessId(IntPtr h, out uint p);
 [DllImport("user32.dll")] static extern bool PostMessageW(IntPtr h, uint m, IntPtr w, IntPtr l);
 [DllImport("user32.dll")] static extern bool AllowSetForegroundWindow(uint p);
 [DllImport("user32.dll")] static extern IntPtr SendMessageTimeoutW(IntPtr h, uint m, IntPtr w, IntPtr l, uint f, uint t, out IntPtr r);
 [DllImport("user32.dll")] static extern int GetMenuItemCount(IntPtr m);
 [DllImport("user32.dll",CharSet=CharSet.Unicode)] static extern int GetMenuStringW(IntPtr m, uint i, StringBuilder s, int n, uint f);
 [DllImport("user32.dll")] static extern bool IsWindowVisible(IntPtr h);
 static IntPtr Of(string c, uint pid, bool shown) { IntPtr h = IntPtr.Zero; while ((h = FindWindowExW(IntPtr.Zero, h, c, null)) != IntPtr.Zero) { uint p; GetWindowThreadProcessId(h, out p); if (p == pid && (!shown || IsWindowVisible(h))) return h; } return IntPtr.Zero; }
 public static string Click(uint pid) { IntPtr h = Of("tray_icon_app", pid, false); if (h == IntPtr.Zero) return "no icon"; AllowSetForegroundWindow(pid); PostMessageW(h, 6002, IntPtr.Zero, (IntPtr)0x204); PostMessageW(h, 6002, IntPtr.Zero, (IntPtr)0x205); return "clicked the icon with the right button"; }
 public static string Read(uint pid) { IntPtr h = Of("#32768", pid, true); if (h == IntPtr.Zero) return "no menu open"; IntPtr m; SendMessageTimeoutW(h, 0x1E1, IntPtr.Zero, IntPtr.Zero, 2, 3000, out m); int n = GetMenuItemCount(m); var o = new List<string>(); for (uint i = 0; i < n; i++) { var s = new StringBuilder(200); GetMenuStringW(m, i, s, 200, 0x400); o.Add(s.Length == 0 ? "---" : s.ToString()); } return n + " items: " + string.Join(" | ", o); }
}
"@
    function Menu($t, $shot) { $id = [uint32](Get-Process fazer-ai-audie | Select-Object -First 1).Id; Say "tray, ${t}: $([T]::Click($id))"; Start-Sleep 2; Shot $shot; Say "tray menu, ${t}: $([T]::Read($id))"; Keys 0x1B; Start-Sleep 1; Say "after Esc: $([T]::Read($id))" }
    function State($t) { Call $t 'window.__TAURI_INTERNALS__.invoke("update_state")' }
    Head "control: the normal app, with a newer version published"
    InstallNormal $setup; Settings (Json "finished"); User "$NORMAL\fazer-ai-audie.exe"; Start-Sleep 25; Call "version and place" 'window.__TAURI_INTERNALS__.invoke("app_info")'; State "update state"; Shot "s12-normal"; Menu "the normal app" "bandeja-normal"; StopApp
    $u = Get-ChildItem $NORMAL -Filter unins*.exe | Select-Object -First 1; Start-Process $u.FullName /S -Wait; Start-Sleep 5; Remove-Item $ROAM, $LOC -Recurse -Force -EA SilentlyContinue; Say "normal app there: $(Test-Path "$NORMAL\fazer-ai-audie.exe")"
    Head "the package alone, with the same newer version published"
    $made = Get-Item "store\*.msix"; $script:msix = "$root\$($made.Name)"; Copy-Item $made.FullName $script:msix
    $c = New-SelfSignedCertificate -Type Custom -Subject "CN=00000000-0000-0000-0000-000000000000" -KeyUsage DigitalSignature -CertStoreLocation Cert:\CurrentUser\My -TextExtension "2.5.29.37={text}1.3.6.1.5.5.7.3.3", "2.5.29.19={text}"; Export-Certificate -Cert $c -FilePath "$env:RUNNER_TEMP\c.cer" | Out-Null; foreach ($s in "TrustedPeople", "Root") { Import-Certificate -FilePath "$env:RUNNER_TEMP\c.cer" -CertStoreLocation "Cert:\LocalMachine\$s" | Out-Null }
    & (KitTool signtool.exe) sign /fd SHA256 /sha1 $c.Thumbprint $script:msix 2>&1 | Out-Host
    InstallMsix; OpenMsix 65; Call "version and place" 'window.__TAURI_INTERNALS__.invoke("app_info")'; State "update state after 65 s"; Menu "the package, after 65 s" "bandeja-store-1"; Call "check" 'window.__TAURI_INTERNALS__.invoke("update_check")'; Start-Sleep 10; State "state after check"; Call "install" 'window.__TAURI_INTERNALS__.invoke("update_install")'; foreach ($i in 1..10) { State "state after install, $($i * 3) s"; Start-Sleep 3 }; Shot "s12-store"; Menu "the package, after check and install" "bandeja-store-2"; Report
    Say "copies outside the package: $(@(Get-ChildItem $env:LOCALAPPDATA, $env:ProgramFiles, ${env:ProgramFiles(x86)} -Recurse -Depth 3 -Filter fazer-ai-audie.exe -EA SilentlyContinue | Where-Object { $_.FullName -notmatch 'WindowsApps' }).Count), folder of the normal app: $(Test-Path $NORMAL), entries of an installer: $(@(Get-ItemProperty HKCU:\Software\Microsoft\Windows\CurrentVersion\Uninstall\*, HKLM:\Software\Microsoft\Windows\CurrentVersion\Uninstall\* -EA SilentlyContinue | Where-Object DisplayName -match audie).Count)"
    Logs
  }
  "chama" {
    $id = "FazerAI.audie"; $script:NAME = $id; $NAME = $id
    setx WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS "--force-renderer-accessibility --remote-debugging-port=9222 --remote-allow-origins=*" | Out-Null
    foreach ($h in "HKLM:", "HKCU:") { New-Item "$h\SOFTWARE\Policies\Microsoft\Edge\WebView2\AdditionalBrowserArguments" -Force | Out-Null; Set-ItemProperty "$h\SOFTWARE\Policies\Microsoft\Edge\WebView2\AdditionalBrowserArguments" -Name "*" -Value "--remote-debugging-port=9222 --remote-allow-origins=*" }
    function Call($t, $e) { $env:EXPR = $e; Say "$t = $(node "$root\msix\cdp.mjs")" }
    function Older($exe) { $b = [IO.File]::ReadAllBytes($exe); $t = [Text.Encoding]::GetEncoding(28591).GetString($b); $n = ([regex]::Matches($t, "0\.6\.1")).Count; [IO.File]::WriteAllBytes($exe, [Text.Encoding]::GetEncoding(28591).GetBytes($t.Replace("0.6.1", "0.6.0"))); Say "made older in $n places: $exe" }
    function Windows-Of { $n = 0; foreach ($p in (Get-Process fazer-ai-audie -EA SilentlyContinue)) { $c = New-Object Windows.Automation.PropertyCondition ([Windows.Automation.AutomationElement]::ProcessIdProperty), $p.Id; foreach ($w in [Windows.Automation.AutomationElement]::RootElement.FindAll("Children", $c)) { if (-not $w.Current.IsOffscreen -and $w.Current.BoundingRectangle.Width -gt 200) { $n++; Say "window: $($w.Current.Name) $($w.Current.BoundingRectangle)" } } }; Say "windows of the settings on screen: $n, processes alive: $(@(Apps).Count)" }
    function Block($on) { $h = "$env:SystemRoot\System32\drivers\etc\hosts"; if ($on) { Add-Content $h "`r`n127.0.0.1 github.com`r`n" } else { [IO.File]::WriteAllText($h, ((Get-Content $h) -notmatch "github.com" -join "`r`n")) }; ipconfig /flushdns | Out-Null; Say "github.com blocked: $on" }
    function Shell-Folders { $s = New-Object -ComObject Shell.Application; @($s.Windows()) | Where-Object { $_.LocationURL } | ForEach-Object { $f = ([uri]$_.LocationURL).LocalPath; Say "folder open: $f, exists $(Test-Path $f)"; Get-ChildItem $f -EA SilentlyContinue | ForEach-Object { "      $($_.Name) $($_.Length) written $($_.LastWriteTime.ToString('HH:mm:ss')), last line: $(Get-Content $_.FullName -Tail 1)" } | Out-Host; $_.Quit() } }
    function Task { $v = (Get-ItemProperty "HKCU:\Software\Classes\Local Settings\Software\Microsoft\Windows\CurrentVersion\AppModel\SystemAppData\$pfn\audieLogin" -EA SilentlyContinue).State; "startup task state: $v (0 off, 1 off by the person, 2 on)" }
    $logs = 'window.__TAURI_INTERNALS__.invoke("page_open", { page: "logs" })'

    Head "s15, s11, s12: the normal app, one version older than the published one"
    InstallNormal $setup; Older "$NORMAL\fazer-ai-audie.exe"; Settings (Json "finished" "true" "true" "true"); User "$NORMAL\fazer-ai-audie.exe"; Start-Sleep 25; Get-CimInstance Win32_Process -Filter "Name='msedgewebview2.exe'" | Where-Object { $_.CommandLine -notmatch "--type=" } | ForEach-Object { Say "browser: $($_.CommandLine)" }
    RunKey "on"; Call "version and place" 'window.__TAURI_INTERNALS__.invoke("app_info")'; Call "update state" 'window.__TAURI_INTERNALS__.invoke("update_state")'; Call "open the records" $logs; Start-Sleep 5; Shell-Folders
    StopApp; User "$NORMAL\fazer-ai-audie.exe" "--hidden"; Start-Sleep 20; Windows-Of; StopApp
    Settings (Json "finished"); User "$NORMAL\fazer-ai-audie.exe"; Start-Sleep 15; RunKey "off"; StopApp
    Block $true; Settings (Json "finished"); User "$NORMAL\fazer-ai-audie.exe"; Start-Sleep 60; Say "control, looks for updates with github.com blocked:"; Get-ChildItem "$LOC\logs" | Get-Content -Encoding UTF8 | Out-Host; StopApp

    Head "s11, s12: the package, one version older too, with the normal app still there (s14)"
    $made = Get-Item "store\*.msix"; $x = "$env:RUNNER_TEMP\older"; & (KitTool makeappx.exe) unpack /p $made.FullName /d $x /o /nv | Select-Object -Last 1 | Out-Host; Remove-Item "$x\AppxBlockMap.xml", "$x\AppxSignature.p7x", "$x\``[Content_Types``].xml" -Force -EA SilentlyContinue; Older "$x\fazer-ai-audie.exe"
    $script:msix = "$root\older.msix"; & (KitTool makeappx.exe) pack /d $x /p $script:msix /o /nv | Select-Object -Last 1 | Out-Host
    $c = New-SelfSignedCertificate -Type Custom -Subject "CN=00000000-0000-0000-0000-000000000000" -KeyUsage DigitalSignature -CertStoreLocation Cert:\CurrentUser\My -TextExtension "2.5.29.37={text}1.3.6.1.5.5.7.3.3", "2.5.29.19={text}"; Export-Certificate -Cert $c -FilePath "$env:RUNNER_TEMP\c.cer" | Out-Null; foreach ($s in "TrustedPeople", "Root") { Import-Certificate -FilePath "$env:RUNNER_TEMP\c.cer" -CertStoreLocation "Cert:\LocalMachine\$s" | Out-Null }
    & (KitTool signtool.exe) sign /fd SHA256 /sha1 $c.Thumbprint $script:msix 2>&1 | Select-Object -Last 2 | Out-Host
    InstallMsix; OpenMsix 65; Say "manifest installed:"; Select-String -Path "$($script:where)\AppxManifest.xml" -Pattern "StartupTask|startupTask" | ForEach-Object { "      $($_.Line.Trim())" } | Out-Host; Say (Task)
    Say "github.com still blocked, after 65 s:"; Say "records, outside and in the package:"; foreach ($d in "$LOC\logs", "$(Cache)\Local\$APP\logs") { Say "$d there: $(Test-Path $d)"; if (Test-Path $d) { Get-ChildItem $d | Get-Content -Encoding UTF8 -Tail 12 | Out-Host } }
    Call "open the records (s14)" $logs; Start-Sleep 5; Shell-Folders; StopApp
    Block $false; RunKey "with the package"; $u = Get-ChildItem $NORMAL -Filter unins*.exe | Select-Object -First 1; Start-Process $u.FullName /S -Wait; Start-Sleep 5; Remove-Item $ROAM, $LOC -Recurse -Force -EA SilentlyContinue; Say "normal app there: $(Test-Path "$NORMAL\fazer-ai-audie.exe")"

    Head "s12, s13: the package alone, with a newer version published"
    OpenMsix 65; Call "version and place" 'window.__TAURI_INTERNALS__.invoke("app_info")'; Call "update state after 65 s" 'window.__TAURI_INTERNALS__.invoke("update_state")'; Call "check" 'window.__TAURI_INTERNALS__.invoke("update_check")'; Start-Sleep 10; Call "state after check" 'window.__TAURI_INTERNALS__.invoke("update_state")'; Call "install" 'window.__TAURI_INTERNALS__.invoke("update_install")'; Start-Sleep 20; Call "state after install" 'window.__TAURI_INTERNALS__.invoke("update_state")'
    Call "open the records (s13)" $logs; Start-Sleep 5; Shell-Folders; Say "folder of the normal app there: $(Test-Path $LOC)"

    Logs
  }
  "negado2" {
    foreach ($h in "HKLM:", "HKCU:") { New-Item "$h\SOFTWARE\Policies\Microsoft\Edge\WebView2\AdditionalBrowserArguments" -Force | Out-Null; Set-ItemProperty "$h\SOFTWARE\Policies\Microsoft\Edge\WebView2\AdditionalBrowserArguments" -Name "*" -Value "--remote-debugging-port=9222 --remote-allow-origins=*" }
    function Call($t, $e) { $env:EXPR = $e; Say "$t = $(node "$root\msix\cdp.mjs")" }
    function Press($name) { Call "press $name" "(() => { const b = [...document.querySelectorAll('button, a')].find((x) => x.textContent.trim().startsWith('$name')); b?.click(); return b ? 'pressed' : 'not there'; })()" }
    $text = "document.body.innerText.replace(/\s+/g, ' ').slice(0, 400)"
    Others2 "Allow"; InstallNormal $setup; Settings (Json "downloads" "true" "true"); User "$NORMAL\fazer-ai-audie.exe"; Start-Sleep 12; Press "Baixar e"; WaitModel "canora-portuguese"; WaitModel "parakeet-ultra"; StopApp
    foreach ($where in "Leitura", "Geral") {
      Head "denied with the window open on $where"; Settings (Json "finished"); User "$NORMAL\fazer-ai-audie.exe"; Start-Sleep 12; Press $where; Start-Sleep 2; Call "before" $text
      Others2 "Deny"; Notepad "Ditado: " | Out-Null; Keys 0x11, 0x20; foreach ($t in 2, 4, 10) { Start-Sleep $t; Shot "$where-$t"; Call "after $t more s" $text }; Get-Content "$ROAM\settings.json" -Raw -Encoding UTF8 | Out-Host; Logs; StopApp; Others2 "Allow"
    }
  }
  "negado" {
    Others2 "Allow"; InstallNormal $setup; Settings (Json "downloads" "true" "true"); User "$NORMAL\fazer-ai-audie.exe"; Start-Sleep 12; Click "^Baixar e" | Out-Null; WaitModel "canora-portuguese"; WaitModel "parakeet-ultra"; StopApp
    foreach ($where in "Leitura", "Geral") {
      Head "denied with the window open on $where"; Settings (Json "finished"); User "$NORMAL\fazer-ai-audie.exe"; Start-Sleep 12; if ($where -eq "Geral") { Click "^Geral" | Out-Null; Start-Sleep 2 }
      Others2 "Deny"; Notepad "Ditado: " | Out-Null; Keys 0x11, 0x20; foreach ($t in 2, 4, 10) { Start-Sleep $t; Shot "$where-$t"; Settings-Now }; Screen; Logs; StopApp; Others2 "Allow"
    }
  }
  "wack" {
    InstallNormal $setup; Pack $NORMAL "1.6.1.0"; Start-Process "$NORMAL\uninstall.exe" -ArgumentList /S -Wait
    $k = Get-ChildItem "${env:ProgramFiles(x86)}\Windows Kits\10\App Certification Kit\appcert.exe" -EA SilentlyContinue; Say "appcert: $($k.FullName) $($k.VersionInfo.FileVersion)"
    if ($k) { & $k.FullName reset | Out-Host; $p = Start-Process $k.FullName -ArgumentList "test -appxpackagepath `"$msix`" -reportoutputpath `"$out\wack.xml`"" -PassThru -NoNewWindow -RedirectStandardOutput "$out\appcert.txt"; if (-not $p.WaitForExit(2100000)) { Say "appcert did not end"; Shot "wack"; Stop-Process -Id $p.Id -Force }; Say "appcert ended with $($p.ExitCode)"; Get-Content "$out\appcert.txt" | Select-Object -Last 40 | Out-Host
      if (Test-Path "$out\wack.xml") { $x = [xml](Get-Content "$out\wack.xml"); Say "overall: $($x.REPORT.OVERALL_RESULT)"; $x.SelectNodes("//TEST") | ForEach-Object { "      $($_.RESULT.InnerText) | $($_.NAME) | optional $($_.OPTIONAL) | $((@($_.MESSAGES.MESSAGE.TEXT) | Select-Object -First 80) -join ' / ')" } | Out-Host } }
  }
}
if ($Scene -in "migra") { Logs }
Stop-Transcript | Out-Null; exit 0

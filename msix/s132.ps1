# The sealed scenarios of issue 132. $env:SIDE is "head" (all the tries) or "base" (the control).
$base = $env:SIDE -eq "base"
foreach ($h in "HKLM:", "HKCU:") { New-Item "$h\SOFTWARE\Policies\Microsoft\Edge\WebView2\AdditionalBrowserArguments" -Force | Out-Null; Set-ItemProperty "$h\SOFTWARE\Policies\Microsoft\Edge\WebView2\AdditionalBrowserArguments" -Name "*" -Value "--remote-debugging-port=9222 --remote-allow-origins=*" }
[Console]::OutputEncoding = [Text.Encoding]::UTF8; $env:LIMIT = "5000"
Add-Type -TypeDefinition @"
using System; using System.Text; using System.Collections.Generic; using System.Runtime.InteropServices; using System.Threading;
public static class P {
 [StructLayout(LayoutKind.Sequential)] public struct GTI { public int size; public int flags; public IntPtr active, focus, capture, menu, move, caret; public int l,t,r,b; }
 [StructLayout(LayoutKind.Sequential)] public struct PT { public int x, y; }
 [StructLayout(LayoutKind.Sequential)] public struct KI { public ushort vk, scan; public uint flags, time; public IntPtr extra; }
 [StructLayout(LayoutKind.Sequential)] public struct MI { public int dx, dy; public uint data, flags, time; public IntPtr extra; }
 [StructLayout(LayoutKind.Explicit)] public struct U { [FieldOffset(0)] public MI mi; [FieldOffset(0)] public KI ki; }
 [StructLayout(LayoutKind.Sequential)] public struct IN { public uint type; public U u; }
 delegate bool EP(IntPtr h, IntPtr l);
 [DllImport("user32.dll")] static extern bool EnumWindows(EP e, IntPtr l);
 [DllImport("user32.dll")] static extern bool EnumChildWindows(IntPtr p, EP e, IntPtr l);
 [DllImport("user32.dll")] static extern bool GetGUIThreadInfo(uint t, ref GTI i);
 [DllImport("user32.dll")] static extern uint GetWindowThreadProcessId(IntPtr h, out uint p);
 [DllImport("user32.dll",CharSet=CharSet.Unicode)] static extern int GetClassNameW(IntPtr h, StringBuilder s, int n);
 [DllImport("user32.dll",CharSet=CharSet.Unicode)] static extern int GetWindowTextW(IntPtr h, StringBuilder s, int n);
 [DllImport("user32.dll")] static extern bool IsWindowVisible(IntPtr h);
 [DllImport("user32.dll")] public static extern bool IsIconic(IntPtr h);
 [DllImport("user32.dll")] public static extern IntPtr GetForegroundWindow();
 [DllImport("user32.dll")] public static extern bool MoveWindow(IntPtr h, int x, int y, int w, int t, bool r);
 [DllImport("user32.dll")] public static extern bool ShowWindow(IntPtr h, int c);
 [DllImport("user32.dll")] static extern bool ClientToScreen(IntPtr h, ref PT p);
 [DllImport("user32.dll")] static extern bool SetCursorPos(int x, int y);
 [DllImport("user32.dll")] static extern uint SendInput(uint n, IN[] i, int size);
 [DllImport("user32.dll")] static extern IntPtr SendMessageTimeoutW(IntPtr h, uint m, IntPtr w, IntPtr l, uint f, uint t, out IntPtr r);
 [DllImport("user32.dll")] static extern bool PostMessageW(IntPtr h, uint m, IntPtr w, IntPtr l);
 [DllImport("user32.dll")] static extern bool AllowSetForegroundWindow(uint p);
 [DllImport("user32.dll")] static extern int GetMenuItemCount(IntPtr m);
 [DllImport("user32.dll",CharSet=CharSet.Unicode)] static extern int GetMenuStringW(IntPtr m, uint i, StringBuilder s, int n, uint f);
 static string Class(IntPtr h) { var s = new StringBuilder(200); GetClassNameW(h, s, 200); return s.ToString(); }
 static string Text(IntPtr h) { var s = new StringBuilder(300); GetWindowTextW(h, s, 300); return s.ToString(); }
 public static List<IntPtr> Of(uint pid) { var o = new List<IntPtr>(); EnumWindows((h, l) => { uint p; GetWindowThreadProcessId(h, out p); if (p == pid) o.Add(h); return true; }, IntPtr.Zero); return o; }
 public static IntPtr[] Settings(uint pid) { return Of(pid).FindAll(h => IsWindowVisible(h) && Text(h) == "fazer.ai audie" && Class(h) != "tray_icon_app").ToArray(); }
 public static bool Answers(IntPtr h) { IntPtr r; return SendMessageTimeoutW(h, 0, IntPtr.Zero, IntPtr.Zero, 2, 2000, out r) != IntPtr.Zero; }
 public static IntPtr[] Browser(uint[] pids) { var o = new List<IntPtr>(); EnumWindows((h, l) => { uint p; GetWindowThreadProcessId(h, out p); if (Array.IndexOf(pids, p) >= 0) o.Add(h); EnumChildWindows(h, (c, m) => { uint q; GetWindowThreadProcessId(c, out q); if (Array.IndexOf(pids, q) >= 0 && !o.Contains(c)) o.Add(c); return true; }, IntPtr.Zero); return true; }, IntPtr.Zero); return o.FindAll(h => Answers(h)).ToArray(); }
 public static string Menu(IntPtr w) { uint p; uint t = GetWindowThreadProcessId(w, out p); var g = new GTI(); g.size = Marshal.SizeOf(typeof(GTI)); if (!GetGUIThreadInfo(t, ref g)) return "flags unreadable"; bool bad = (g.flags & 12) != 0 || g.capture != IntPtr.Zero; return (bad ? "MENU" : "ok") + " flags " + g.flags + " capture " + g.capture.ToString("x"); }
 public static int[] Client(IntPtr h) { var p = new PT(); ClientToScreen(h, ref p); return new int[] { p.x, p.y }; }
 [DllImport("user32.dll")] static extern uint MapVirtualKeyW(uint c, uint t);
 static void Send(IN i) { SendInput(1, new IN[] { i }, Marshal.SizeOf(typeof(IN))); }
 public static void Click(int x, int y) { SetCursorPos(x, y); Thread.Sleep(150); var i = new IN(); i.type = 0; i.u.mi.flags = 2; Send(i); Thread.Sleep(50); i.u.mi.flags = 4; Send(i); }
 public static void Key(ushort k, bool up) { var i = new IN(); i.type = 1; i.u.ki.vk = k; i.u.ki.scan = (ushort)MapVirtualKeyW(k, 0); bool ext = k >= 0x21 && k <= 0x28; i.u.ki.flags = (up ? 2u : 0u) | (ext ? 1u : 0u); Send(i); }
 public static void Keys(ushort[] ks) { foreach (var k in ks) { Key(k, false); Thread.Sleep(40); } Thread.Sleep(60); Array.Reverse(ks); foreach (var k in ks) { Key(k, true); Thread.Sleep(40); } }
 public static string OpenMenu(uint pid) { foreach (var h in Of(pid)) if (Class(h) == "#32768" && IsWindowVisible(h)) { IntPtr m; SendMessageTimeoutW(h, 0x1E1, IntPtr.Zero, IntPtr.Zero, 2, 3000, out m); int n = GetMenuItemCount(m); var o = new List<string>(); for (uint i = 0; i < n; i++) { var s = new StringBuilder(200); GetMenuStringW(m, i, s, 200, 0x400); o.Add(s.Length == 0 ? "---" : s.ToString()); } return "menu: " + string.Join(" | ", o); } return "no menu"; }
 public static bool Tray(uint pid) { foreach (var h in Of(pid)) if (Class(h) == "tray_icon_app") { AllowSetForegroundWindow(pid); PostMessageW(h, 6002, IntPtr.Zero, (IntPtr)0x204); PostMessageW(h, 6002, IntPtr.Zero, (IntPtr)0x205); return true; } return false; }
}
"@
$exe = "$NORMAL\fazer-ai-audie.exe"
function Js($e) { $env:EXPR = $e; node "$root\msix\cdp.mjs" }
function Id { [uint32](Get-CimInstance Win32_Process -Filter "Name='fazer-ai-audie.exe'" | Sort-Object CreationDate | Select-Object -First 1).ProcessId }
function Win { $w = [P]::Settings((Id)); if ($w.Count) { $w[0] } else { [IntPtr]::Zero } }
function Browser-Pids { [uint32[]]@(Get-CimInstance Win32_Process -Filter "Name='msedgewebview2.exe'" | Where-Object { $_.CommandLine -match "ai.fazer.reader|fazer-ai-audie" -and $_.CommandLine -notmatch "--type=" } | ForEach-Object { $_.ProcessId }) }
function Fresh($step = "finished") {
  StopApp; Settings (Json $step "true" "true"); User $exe
  for ($i = 0; $i -lt 40 -and (Win) -eq [IntPtr]::Zero; $i++) { Start-Sleep -Milliseconds 500 }
  Start-Sleep 3; [P]::MoveWindow((Win), 0, 0, 656, 520, $true) | Out-Null; Start-Sleep 1; $script:browser = [P]::Browser((Browser-Pids))
}
# The middle of what the page calls by this name, on the screen.
function Spot($js) { $r = Js "(() => { const e = $js; if (!e) return null; e.scrollIntoView({ block: 'nearest' }); const b = e.getBoundingClientRect(); return [Math.round((b.x + b.width / 2) * devicePixelRatio), Math.round((b.y + b.height / 2) * devicePixelRatio)]; })()"; try { $v = $r | ConvertFrom-Json; if ($v.Count -eq 2) { $o = [P]::Client((Win)); return @(($v[0] + $o[0]), ($v[1] + $o[1])) } } catch {}; $null }
$button = { param($n) "[...document.querySelectorAll('button')].find((x) => x.textContent.trim().startsWith('$n'))" }
$script:spots = @{}
function ClickOn($name) { $s = Spot (& $button $name); if ($s) { $script:spots[$name] = $s } else { $s = $script:spots[$name] }; if ($s) { [P]::Click($s[0], $s[1]); $true } else { $false } }
$where = "document.querySelector('[aria-current=page]')?.textContent.trim() ?? ([...document.querySelectorAll('button')].some((x) => x.textContent.trim().startsWith('Configurar depois')) ? 'STEPS' : 'none')"
function Page { ((Js $where) -join "").Trim('"') }
function Note { if (-not $script:note -or $script:note.HasExited) { Get-Process notepad -EA SilentlyContinue | Stop-Process -Force; $script:note = Notepad ""; [P]::MoveWindow($script:note.MainWindowHandle, 670, 0, 350, 400, $true) | Out-Null; Start-Sleep 1 } }
function ToNote { Note; for ($i = 0; $i -lt 4; $i++) { [P]::Click(845, 220); Start-Sleep -Milliseconds 700; if ((Front) -eq "notepad") { return $true } }; $false }
# "Responds", as the scenarios define it. The second reading, 10 s later, counts.
function Once($to, $last) {
  $w = Win; $m = [P]::Menu($w); $dead = @(@($w) + @($script:browser) | Where-Object { -not [P]::Answers($_) }).Count; $front = [P]::GetForegroundWindow() -eq $w -and -not [P]::IsIconic($w)
  $was = Page; if ($was -eq "STEPS") { $to = "Configurar depois" } elseif ($was.StartsWith($to)) { $to = "Leitura" }
  # A click would wake a window that waits, so the first reading of such a window does not click.
  if (-not $last -and (-not $m.StartsWith("ok") -or $dead)) { return @{ ok = $false; front = $front; page = $was; line = "$m, not answering $dead, front $front, page '$was', not clicked" } }
  $did = ClickOn $to; $now = ""; for ($i = 0; $i -lt 6; $i++) { Start-Sleep -Milliseconds 400; $now = Page; if ($now -ne $was -and $now -notmatch "no answer|no page") { break } }
  $moved = $did -and $now -ne $was -and $now -notmatch "no answer|no page"
  @{ ok = ($m.StartsWith("ok") -and $dead -eq 0 -and $moved); front = $front; page = $was; line = "$m, not answering $dead, front $front, page '$was' -> '$now'" }
}
function Responds($name, $to = "Histórico") {
  Start-Sleep 3; $r = Once $to; if (-not $r.ok) { $first = $r; Say "   first reading: $($r.line)"; Shot ("$Scene-" + ($name -replace "[^a-z0-9]+", "-")); Start-Sleep 10; $m = [P]::Menu((Win)); $r = Once $to $true; if (-not $m.StartsWith("ok")) { $r.ok = $false }; $r.front = $first.front; $r.page = $first.page }
  Say "$(if ($r.ok) { 'RESPONDS' } else { 'FROZEN' }) $name | $($r.line)"; $r
}
$script:sum = @()
function Total($id, $ok, $of, $more = "") { $script:sum += "$id [$env:SIDE] responds $ok of $of $more" }
function Start-Over { Fresh }

# What the machine itself opens goes away: the Start menu, the window of WSL and the folders.
function Clear-Screen { Get-Process wsl, StartMenuExperienceHost, SearchHost -EA SilentlyContinue | Stop-Process -Force -EA SilentlyContinue; (New-Object -ComObject Shell.Application).Windows() | ForEach-Object { $_.Quit() }; Start-Sleep 2; Say "in front after clearing: $(Front)" }
$script:misses = 0
function Miss { $script:misses++; if ($script:misses -gt 12) { Say "GAVE UP, notepad never came to the front"; Shot "$Scene-sem-bloco"; exit 1 }; Clear-Screen }
InstallNormal $setup; Others2 "Allow"; Say "side $env:SIDE, installer $setup, version $((Get-Item $exe).VersionInfo.ProductVersion), sha256 $((Get-FileHash $exe).Hash)"
$k = "HKLM:\SOFTWARE\Microsoft\Windows NT\CurrentVersion\Image File Execution Options\wsl.exe"; New-Item $k -Force | Out-Null; Set-ItemProperty $k Debugger "systray.exe"
Clear-Screen; Fresh; Shot "$Scene-inicio"; Say "page: $(Page), browser windows: $($script:browser.Count), client at $([P]::Client((Win)) -join ',')"

if ($Scene -eq "abre") {
  Head "s1: opened again after a click of UI Automation"
  $of = 10; $n = 0; $ok = 0; $front = 0
  while ($n -lt $of) {
    $n++; Click "^Geral" 10 | Out-Null; Start-Sleep 1; if (-not (ToNote)) { Say "notepad not in front, again"; Miss; $n--; continue }
    User $exe; $r = Responds "s1 $n"; if ($r.front) { $front++ }; if ($r.ok) { $ok++ } else { if ($base) { break }; Fresh }
  }
  Total "s1" $ok $n "front $front"
  Head "s2: the shortcut to dictate with the microphone denied"
  Fresh; Others2 "Deny"; $n = 0; $ok = 0; $steps = 0
  while ($n -lt 15) {
    $n++; ClickOn "Geral" | Out-Null; Start-Sleep 1; if (-not (ToNote)) { Say "notepad not in front, again"; Miss; $n--; continue }
    [P]::Keys([uint16[]](0x11, 0x20)); $r = Responds "s2 $n"; if ($r.page -eq "STEPS") { $steps++ }
    if ($r.ok) { $ok++ } else { if ($base) { break }; Fresh }
  }
  Total "s2" $ok $n "steps $steps, notepad has '$(NotepadText $script:note)'"; Others2 "Allow"
  Head "s3: the item of the tray"
  Fresh; $ok = 0; $shown = 0
  foreach ($i in 1..6) {
    ClickOn "Geral" | Out-Null; Start-Sleep 1; $w = Win; if ($i % 2 -eq 0) { [P]::ShowWindow($w, 6) | Out-Null; Start-Sleep 1 }
    ToNote | Out-Null; $t = [P]::Tray((Id)); Start-Sleep 1; Say "tray $t, $([P]::OpenMenu((Id)))"; if ($i -eq 1) { Shot "s3-bandeja" }
    [P]::Keys([uint16[]](, 0x28)); [P]::Keys([uint16[]](, 0x0D))
    $r = Responds "s3 $i $(if ($i % 2 -eq 0) { 'minimized' })"; if ((Win) -ne [IntPtr]::Zero -and -not [P]::IsIconic((Win))) { $shown++ }; if ($r.ok) { $ok++ } else { Fresh }
  }
  Total "s3" $ok 6 "visible and not minimized $shown"
}
if ($Scene -eq "alt") {
  Head "s4: Alt alone"
  $ok = 0; foreach ($i in 1..10) { if ($i % 2) { ClickOn "Geral" | Out-Null } else { Click "^Geral" 10 | Out-Null }; Start-Sleep 1; Say "in front: $(Front)"; [P]::Keys([uint16[]](, 0x12)); $r = Responds "s4 $i"; $m = [P]::OpenMenu((Id)); if ($m -ne "no menu") { Say "MENU LEFT $m" }; if ($r.ok) { $ok++ } else { Fresh } }
  ClickOn "Geral" | Out-Null; Start-Sleep 1; foreach ($i in 1..5) { [P]::Keys([uint16[]](, 0x12)); Start-Sleep -Milliseconds 100 }; $r = Responds "s4 five in a row"; if (-not $r.ok) { Fresh }
  Total "s4" $ok 10 "five in a row $($r.ok)"
}
if ($Scene -eq "espaco") {
  Head "s5: Alt+Space"
  $ok = 0; $menus = 0; $gone = 0
  foreach ($i in 1..5) { ClickOn "Geral" | Out-Null; Start-Sleep 1; [P]::Keys([uint16[]](0x12, 0x20)); Start-Sleep 1; $m = [P]::OpenMenu((Id)); Say "s5 $i $m"; if ($m -ne "no menu") { $menus++ }; if ($i -eq 1) { Shot "s5-menu" }; [P]::Keys([uint16[]](, 0x1B)); Start-Sleep 1; if ([P]::OpenMenu((Id)) -eq "no menu") { $gone++ }; $r = Responds "s5 $i"; if ($r.ok) { $ok++ } elseif ($i -lt 5) { Fresh } }
  Total "s5" $ok 5 "menus opened $menus, gone after Esc $gone"
  Head "s5b: the items of the menu still work"
  function Box { $w = [Windows.Automation.AutomationElement]::FromHandle((Win)).Current.BoundingRectangle; "$([int]$w.X),$([int]$w.Y) $([int]$w.Width)x$([int]$w.Height)" }
  Fresh; ClickOn "Geral" | Out-Null; Start-Sleep 1; Say "at $(Box)"
  [P]::Keys([uint16[]](0x12, 0x20)); Start-Sleep 1; [P]::Keys([uint16[]](, 0x58)); Start-Sleep 2; Say "maximize: $(Box)"
  [P]::Keys([uint16[]](0x12, 0x20)); Start-Sleep 1; [P]::Keys([uint16[]](, 0x52)); Start-Sleep 2; Say "restore: $(Box)"
  [P]::Keys([uint16[]](0x12, 0x20)); Start-Sleep 1; [P]::Keys([uint16[]](, 0x4D)); Start-Sleep 1; foreach ($k in 1..5) { [P]::Keys([uint16[]](, 0x27)) }; [P]::Keys([uint16[]](, 0x0D)); Start-Sleep 1; Say "move to the right: $(Box)"
  $r = Responds "s5b after moving"
  [P]::Keys([uint16[]](0x12, 0x20)); Start-Sleep 1; [P]::Keys([uint16[]](, 0x4E)); Start-Sleep 2; Say "minimize: minimized $([P]::IsIconic((Win)))"
}
if ($Scene -eq "teclas") {
  if (-not $base) {
    Head "s6: Alt+F4"
    $ok = 0
    foreach ($i in 1..3) {
      Fresh; ClickOn "Geral" | Out-Null; Start-Sleep 1; $id = Id; [P]::Keys([uint16[]](0x12, 0x73)); Start-Sleep 5; $left = [P]::Settings($id).Count; $alive = [bool](Get-Process -Id $id -EA SilentlyContinue)
      foreach ($k in 1..5) { Start-Process explorer.exe "`"$exe`"" }; Start-Sleep 10; $now = [P]::Settings($id).Count; $all = @(Get-Process fazer-ai-audie -EA SilentlyContinue).Count
      [P]::MoveWindow((Win), 0, 0, 656, 520, $true) | Out-Null; $script:browser = [P]::Browser((Browser-Pids)); $r = Responds "s6 $i"; Say "s6 ${i}: windows after Alt+F4 $left, same process alive $alive, windows after five $now, processes $all"; if ($r.ok -and $left -eq 0 -and $alive -and $now -eq 1) { $ok++ }
    }
    Total "s6" $ok 3
  }
  Head "s7: the keys the page uses"
  $f = "(() => { const a = document.activeElement; return a.tagName + ' ' + (a.getAttribute('aria-label') ?? a.textContent.trim()).slice(0, 40); })()"
  $speed = "document.querySelector('input[type=range]')"; $mudar = "[...document.querySelectorAll('button')].filter((x) => x.textContent.trim() === 'Mudar')[0]"
  foreach ($i in 1..$(if ($base) { 1 } else { 2 })) {
    Head "s7 round $i"; Fresh; Say "a. starts at $(Page)"; ClickOn "Geral" | Out-Null; Start-Sleep 1; Say "b. clicked: $(Page), in front $(Front)"
    [P]::Keys([uint16[]](0x12, 0x25)); Start-Sleep 1; Say "c. Alt+Left: $(Page)"; [P]::Keys([uint16[]](0x12, 0x27)); Start-Sleep 1; Say "d. Alt+Right: $(Page)"
    foreach ($k in 1..3) { [P]::Keys([uint16[]](, 0x09)); Start-Sleep -Milliseconds 400; Say "e. Tab ${k}: $(Js $f)" }; [P]::Keys([uint16[]](0x10, 0x09)); Start-Sleep -Milliseconds 400; Say "f. Shift+Tab: $(Js $f)"
    for ($k = 0; $k -lt 30 -and ((Js $f) -notmatch "BUTTON Leitura"); $k++) { [P]::Keys([uint16[]](, 0x09)); Start-Sleep -Milliseconds 150 }; Say "g. focus on: $(Js $f)"; [P]::Keys([uint16[]](, 0x0D)); Start-Sleep 1; Say "h. Enter: $(Page)"
    Js "$speed.focus()" | Out-Null; $a = Js "$speed.value"; [P]::Keys([uint16[]](, 0x27)); Start-Sleep 1; $b = Js "$speed.value"; [P]::Keys([uint16[]](, 0x25)); Start-Sleep 1; Say "i. speed: $a, Right $b, Left $(Js "$speed.value")"
    $before = Js "$mudar.parentElement.innerText"; $s = Spot $mudar; [P]::Click($s[0], $s[1]); Start-Sleep 1; $rec = Js "document.querySelector('[role=status]')?.innerText"; [P]::Keys([uint16[]](0x12, 0x4B)); Start-Sleep 1; Say "j. shortcut: before $before, recording $rec, after Alt+K $(Js "$mudar.parentElement.innerText")"; Shot "s7-atalho-$i"
    $s = Spot $mudar; [P]::Click($s[0], $s[1]); Start-Sleep 1; [P]::Keys([uint16[]](0x11, 0x10, 0x53)); Start-Sleep 1; Say "k. shortcut back: $(Js "$mudar.parentElement.innerText")"
    ClickOn "Enviar feedback" | Out-Null; Start-Sleep 1; $s = Spot "document.querySelector('textarea')"; [P]::Click($s[0], $s[1]); Start-Sleep -Milliseconds 500; foreach ($k in 0x41, 0x42, 0x43, 0x20, 0x31, 0x32, 0x33) { [P]::Keys([uint16[]](, $k)) }; Start-Sleep -Milliseconds 500; Say "l. feedback has: $(Js "document.querySelector('textarea').value")"
    $r = Responds "s7 $i"; Say "s7 $i after everything: $($r.ok)"
  }
}
Get-Process notepad -EA SilentlyContinue | Stop-Process -Force; StopApp; Logs
Head "totals"; $script:sum | Out-Host; $script:sum | Set-Content "$out\totals.txt"

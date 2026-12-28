$ErrorActionPreference="Continue"; $ProgressPreference="SilentlyContinue"; New-Item -ItemType Directory -Force out | Out-Null; $out=(Resolve-Path out).Path
Add-Type -AssemblyName System.Windows.Forms,System.Drawing,UIAutomationClient,UIAutomationTypes
Add-Type @"
using System; using System.Runtime.InteropServices;
public static class W {
 [DllImport("user32.dll")] public static extern bool SetProcessDpiAwarenessContext(IntPtr v);
 [DllImport("user32.dll")] public static extern bool SetCursorPos(int x,int y);
 [DllImport("user32.dll")] public static extern bool GetCursorPos(out P p);
 [DllImport("user32.dll")] public static extern void mouse_event(uint f,uint x,uint y,uint d,UIntPtr e);
 [DllImport("user32.dll")] public static extern int GetSystemMetrics(int i);
 [DllImport("user32.dll")] public static extern bool ShowWindow(IntPtr h,int c);
 [DllImport("user32.dll",CharSet=CharSet.Unicode)] public static extern IntPtr FindWindowExW(IntPtr p,IntPtr a,string c,string t);
 public static int HideConsoles(){ int n=0; IntPtr h=IntPtr.Zero; while((h=FindWindowExW(IntPtr.Zero,h,"ConsoleWindowClass",null))!=IntPtr.Zero){ ShowWindow(h,0); n++; } return n; }
 [StructLayout(LayoutKind.Sequential)] public struct P { public int X,Y; }
 [StructLayout(LayoutKind.Sequential,CharSet=CharSet.Unicode)] public struct DM { [MarshalAs(UnmanagedType.ByValTStr,SizeConst=32)] public string n; public short sv,dv,sz,de; public int f; public int px,py,o,fo; public short c,d,y,tt,co; [MarshalAs(UnmanagedType.ByValTStr,SizeConst=32)] public string fn; public short lp; public int bpp,w,h,fl,fr,a,b,cc,dd,e,ff,g,hh; }
 [DllImport("user32.dll",CharSet=CharSet.Unicode)] public static extern bool EnumDisplaySettingsW(string d,int m,ref DM x);
 [DllImport("user32.dll",CharSet=CharSet.Unicode)] public static extern int ChangeDisplaySettingsW(ref DM x,int f);
 public static int Res(int w,int h){ DM d=new DM(); d.sz=(short)Marshal.SizeOf(typeof(DM)); EnumDisplaySettingsW(null,-1,ref d); d.w=w; d.h=h; d.f=0x80000|0x100000; return ChangeDisplaySettingsW(ref d,1); }
 // The scale of the screen, changed without signing out. Undocumented, the one the Settings app uses.
 [StructLayout(LayoutKind.Sequential)] public struct HD { public int type; public int size; public uint lo; public int hi; public uint id; }
 [StructLayout(LayoutKind.Sequential)] public struct SetDpi { public HD h; public int rel; }
 [StructLayout(LayoutKind.Sequential)] public struct GetDpi { public HD h; public int min,cur,max; }
 [DllImport("user32.dll")] public static extern int GetDisplayConfigBufferSizes(uint f,out uint p,out uint m);
 [DllImport("user32.dll")] public static extern int QueryDisplayConfig(uint f,ref uint p,[Out] byte[] pa,ref uint m,[Out] byte[] ma,IntPtr z);
 [DllImport("user32.dll")] public static extern int DisplayConfigSetDeviceInfo(ref SetDpi s);
 [DllImport("user32.dll")] public static extern int DisplayConfigGetDeviceInfo(ref GetDpi s);
 public static string Dpi(int steps){ uint p,m; GetDisplayConfigBufferSizes(2,out p,out m); var pa=new byte[p*72]; var ma=new byte[m*64]; int r=QueryDisplayConfig(2,ref p,pa,ref m,ma,IntPtr.Zero); if(r!=0) return "query "+r;
  var h=new HD(); h.lo=BitConverter.ToUInt32(pa,0); h.hi=BitConverter.ToInt32(pa,4); h.id=BitConverter.ToUInt32(pa,8);
  var g=new GetDpi(); g.h=h; g.h.type=-3; g.h.size=Marshal.SizeOf(typeof(GetDpi)); int a=DisplayConfigGetDeviceInfo(ref g);
  var s=new SetDpi(); s.h=h; s.h.type=-4; s.h.size=Marshal.SizeOf(typeof(SetDpi)); s.rel=Math.Min(g.max, g.min+(-g.min)+steps); int b=DisplayConfigSetDeviceInfo(ref s); return "get "+a+" min "+g.min+" cur "+g.cur+" max "+g.max+" set "+s.rel+" -> "+b; }
}
"@
[W]::SetProcessDpiAwarenessContext([IntPtr](-4)) | Out-Null
function Shot($n){ $w=[W]::GetSystemMetrics(0); $h=[W]::GetSystemMetrics(1); $i=New-Object System.Drawing.Bitmap $w,$h; $g=[System.Drawing.Graphics]::FromImage($i); try{$g.CopyFromScreen(0,0,0,0,$i.Size)}catch{"shot $n $_"}; $i.Save("$out\$n.png"); "$n ${w}x$h" }
function Glide($x,$y,$ms=900){ $p=New-Object W+P; [W]::GetCursorPos([ref]$p)|Out-Null; $n=[int]($ms/12); for($i=1;$i -le $n;$i++){ $t=$i/$n; $e= if($t -lt .5){4*$t*$t*$t}else{1-[math]::Pow(-2*$t+2,3)/2}; [W]::SetCursorPos([int]($p.X+($x-$p.X)*$e),[int]($p.Y+($y-$p.Y)*$e))|Out-Null; Start-Sleep -Milliseconds 12 } }
function Click($times=1){ 1..$times | % { [W]::mouse_event(2,0,0,0,[UIntPtr]::Zero); Start-Sleep -Milliseconds 60; [W]::mouse_event(4,0,0,0,[UIntPtr]::Zero); Start-Sleep -Milliseconds 90 } }
function Find($re,$secs=15){ $end=(Get-Date).AddSeconds($secs); while((Get-Date) -lt $end){ $all=[Windows.Automation.AutomationElement]::RootElement.FindAll("Children",[Windows.Automation.Condition]::TrueCondition); foreach($w in $all){ try{ foreach($e in $w.FindAll("Descendants",[Windows.Automation.Condition]::TrueCondition)){ if($e.Current.Name -match $re -and -not $e.Current.BoundingRectangle.IsEmpty){ return $e } } }catch{} }; Start-Sleep -Milliseconds 300 }; "not found: $re" | Out-Host; $null }
function At($e){ $r=$e.Current.BoundingRectangle; "$($e.Current.Name) $r" | Out-Host; ,@([int]($r.X+$r.Width/2),[int]($r.Y+$r.Height/2)) }

New-Item -Force HKLM:\SOFTWARE\Policies\Microsoft\Windows\System | Out-Null
Set-ItemProperty HKLM:\SOFTWARE\Policies\Microsoft\Windows\System EnableSmartScreen 1 -Type DWord; Set-ItemProperty HKLM:\SOFTWARE\Policies\Microsoft\Windows\System ShellSmartScreenLevel Warn
Set-ItemProperty HKLM:\SOFTWARE\Microsoft\Windows\CurrentVersion\Explorer SmartScreenEnabled Warn
New-Item -Force HKLM:\SOFTWARE\Policies\Microsoft\Windows\OOBE | Out-Null; Set-ItemProperty HKLM:\SOFTWARE\Policies\Microsoft\Windows\OOBE DisablePrivacyExperience 1 -Type DWord
# The folder window asks the Linux subsystem for its files, and that opens a console on top of everything.
$k="HKLM:\SOFTWARE\Microsoft\Windows NT\CurrentVersion\Image File Execution Options\wsl.exe"; New-Item -Force $k | Out-Null; Set-ItemProperty $k Debugger "C:\Windows\System32\rundll32.exe"
$k="HKCU:\Software\Classes\CLSID\{B2B4A4D1-2754-4140-A2EB-9A76D9D7CDC6}"; New-Item -Force $k | Out-Null; Set-ItemProperty $k System.IsPinnedToNameSpaceTree 0 -Type DWord
$t=Get-Date; Install-Language pt-BR -CopyToSettings | Out-Null; "lang $([int]((Get-Date)-$t).TotalSeconds) s"
Set-WinUserLanguageList (New-WinUserLanguageList pt-BR) -Force; Set-WinUILanguageOverride -Language pt-BR; Set-Culture pt-BR; Set-WinHomeLocation 32
Set-ItemProperty "HKCU:\Control Panel\Desktop" PreferredUILanguages @("pt-BR") -Type MultiString
"res $([W]::Res(1920,1080))"; Start-Sleep 3; "dpi $([W]::Dpi(2))"; Start-Sleep 3
"procs: $((Get-Process | select -Expand Name -Unique) -join ' ')"
Get-Process WWAHost,UserOOBEBroker,CloudExperienceHostBroker,WebExperienceHostApp -EA SilentlyContinue | Stop-Process -Force
Set-ItemProperty HKCU:\Software\Microsoft\Windows\CurrentVersion\Explorer\Advanced HideIcons 1 -Type DWord
Stop-Process -Name explorer -Force -EA SilentlyContinue; Start-Sleep 5; if(-not (Get-Process explorer -EA SilentlyContinue)){ Start-Process explorer }; Start-Sleep 15; Shot 1-limpo
if(-not (Get-Command ffmpeg -EA SilentlyContinue)){ choco install ffmpeg -y --no-progress | select -Last 3; $env:PATH=[Environment]::GetEnvironmentVariable("PATH","Machine")+";C:\ProgramData\chocolatey\bin" }
$rel=Invoke-RestMethod https://api.github.com/repos/fazer-ai/audie/releases/tags/v0.6.0; $a=$rel.assets | ? { $_.name -match "x64.*setup\.exe$" } | select -First 1; "asset $($a.name)"
$dl="$HOME\Downloads"; New-Item -ItemType Directory -Force $dl | Out-Null; $f=Join-Path $dl $a.name; curl.exe -sSfL -o $f $a.browser_download_url
Set-Content -LiteralPath $f -Stream Zone.Identifier -Value "[ZoneTransfer]`r`nZoneId=3`r`nHostUrl=$($a.browser_download_url)"
[W]::SetCursorPos(1500,850)|Out-Null
Start-Process explorer $dl; Start-Sleep 12; Get-Process wsl -EA SilentlyContinue | Stop-Process -Force; "consoles $([W]::HideConsoles())"; Start-Sleep 2; Shot 2-downloads
$rec=Start-Process ffmpeg -ArgumentList "-y -loglevel warning -f gdigrab -framerate 30 -draw_mouse 1 -t 45 -i desktop -c:v libx264 -preset ultrafast -crf 12 -pix_fmt yuv420p `"$out\aviso.mp4`"" -PassThru -NoNewWindow -RedirectStandardError "$out\ffmpeg.txt"
Start-Sleep 3; "consoles $([W]::HideConsoles())"
$e=Find "audie.*setup"; if($e){ $p=At $e; Glide $p[0] $p[1] 1300; Start-Sleep -Milliseconds 400; Click 2 }
$e=Find "^(Mais informa|More info)" 25; Start-Sleep 3; Shot 3-aviso
if($e){ $p=At $e; Glide $p[0] $p[1] 1200; Start-Sleep -Milliseconds 500; Click }
$e=Find "(assim mesmo|Run anyway)" 10; Start-Sleep 2; Shot 4-executar
if($e){ $p=At $e; Glide $p[0] $p[1] 1200; Start-Sleep -Milliseconds 700; Click }
Start-Sleep 8; Shot 5-instalador
$rec.WaitForExit(60000) | Out-Null; Get-Content "$out\ffmpeg.txt" -Tail 5

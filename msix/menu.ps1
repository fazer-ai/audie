Get-Process wsl, StartMenuExperienceHost, SearchHost -EA SilentlyContinue | Stop-Process -Force -EA SilentlyContinue
Add-Type -ReferencedAssemblies System.Windows.Forms, System.Drawing -TypeDefinition @"
using System; using System.Text; using System.Windows.Forms; using System.Runtime.InteropServices; using System.Threading; using System.Drawing;
public class F : Form {
 [StructLayout(LayoutKind.Sequential)] public struct GTI { public int size; public int flags; public IntPtr active, focus, capture, menu, move, caret; public int l,t,r,b; }
 [DllImport("user32.dll")] static extern bool GetGUIThreadInfo(uint t, ref GTI i);
 [DllImport("user32.dll")] static extern uint GetWindowThreadProcessId(IntPtr h, IntPtr p);
 [DllImport("user32.dll")] static extern bool EndMenu();
 [DllImport("user32.dll")] static extern bool SetCursorPos(int x, int y);
 [DllImport("user32.dll")] static extern void mouse_event(uint f, int x, int y, uint d, IntPtr e);
 [DllImport("user32.dll")] static extern bool PostMessageW(IntPtr h, uint m, IntPtr w, IntPtr l);
 [DllImport("user32.dll")] static extern void keybd_event(byte k, byte s, uint f, IntPtr e);
 [DllImport("user32.dll")] static extern bool SetForegroundWindow(IntPtr h);
 [DllImport("user32.dll")] static extern IntPtr GetForegroundWindow();
 public string Mode; public StringBuilder Log = new StringBuilder();
 public static int Flags(IntPtr h) { var g = new GTI(); g.size = Marshal.SizeOf(typeof(GTI)); GetGUIThreadInfo(GetWindowThreadProcessId(h, IntPtr.Zero), ref g); return g.flags; }
 protected override void WndProc(ref Message m) {
  int c = m.Msg; bool shown = c == 0x112 || c == 0x116 || c == 0x117 || c == 0x125 || c == 0x11F || c == 0x211 || c == 0x212 || c == 0x1F || c == 0x215 || c == 0x8001 || c == 0x231 || c == 0x232;
  if (shown) Log.Append(string.Format(" {0:X}({1:X},{2:X})f{3}", c, m.WParam.ToInt64(), m.LParam.ToInt64(), Flags(Handle)));
  base.WndProc(ref m);
  bool closed = c == 0x125 && ((m.LParam.ToInt64() >> 16) & 0xFFFF) == 0x2000;
  if (closed && Mode == "end") Log.Append(" EndMenu=" + EndMenu());
  if (closed && Mode == "post-end") PostMessageW(Handle, 0x8001, IntPtr.Zero, IntPtr.Zero);
  if (closed && Mode == "post-cancel") PostMessageW(Handle, 0x1F, IntPtr.Zero, IntPtr.Zero);
  if (c == 0x8001 && (Flags(Handle) & 4) != 0) Log.Append(" EndMenu=" + EndMenu());
 }
 static void Key(byte k) { keybd_event(k, 0, 0, IntPtr.Zero); Thread.Sleep(40); keybd_event(k, 0, 2, IntPtr.Zero); Thread.Sleep(40); }
 static void OpenIt() { keybd_event(0x12, 0, 0, IntPtr.Zero); Thread.Sleep(40); Key(0x20); keybd_event(0x12, 0, 2, IntPtr.Zero); Thread.Sleep(700); }
 public static void Try(string mode) {
  F f = null; var up = new ManualResetEvent(false);
  var t = new Thread(() => { f = new F { Mode = mode, Text = "menu", StartPosition = FormStartPosition.Manual, Location = new Point(100, 100), Size = new Size(500, 300), TopMost = true }; f.Shown += (a, b) => up.Set(); Application.Run(f); });
  t.IsBackground = true; t.SetApartmentState(ApartmentState.STA); t.Start(); up.WaitOne(); IntPtr h = IntPtr.Zero; f.Invoke((Action)(() => { h = f.Handle; f.Activate(); })); SetForegroundWindow(h); Thread.Sleep(700);
  Console.WriteLine("## " + mode + " front " + (GetForegroundWindow() == h));
  foreach (var item in new byte[] { 0x4D, 0x53 }) {
   SetForegroundWindow(h); f.Log.Clear(); int was = f.Left, wide = f.Width;
   SetCursorPos(f.Left + 200, f.Top + 12); Thread.Sleep(200); mouse_event(8, 0, 0, 0, IntPtr.Zero); Thread.Sleep(50); mouse_event(16, 0, 0, 0, IntPtr.Zero); Thread.Sleep(900);
   int open = Flags(h); Key(item); Thread.Sleep(500); int during = Flags(h); for (int i = 0; i < 5; i++) Key(0x27); Key(0x0D); Thread.Sleep(500);
   Console.WriteLine("state right click, " + (item == 0x4D ? "move" : "size") + ": open f" + open + ", during f" + during + ", left " + was + " to " + f.Left + ", width " + wide + " to " + f.Width + ", f" + Flags(h)); Console.WriteLine("  move:" + f.Log);
  }
  SetForegroundWindow(h); OpenIt(); f.Log.Clear(); Key(0x1B); Thread.Sleep(500); Console.WriteLine("state Alt+Space, Esc f" + Flags(h));
  f.BeginInvoke((Action)(() => f.Close())); t.Join(3000);
 }
}
"@
foreach ($m in "none", "post-end", "post-cancel", "post-end", "post-cancel") { [F]::Try($m) }

//! Throwaway probe: what UI Automation's TextPattern gives for the selection of the app in front.
use std::{collections::HashMap, ptr, thread::sleep, time::{Duration, Instant}};
use unicode_segmentation::UnicodeSegmentation;
use windows::core::{Interface, BOOL, BSTR, PWSTR};
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::Security::*;
use windows::Win32::System::Com::*;
use windows::Win32::System::DataExchange::*;
use windows::Win32::System::Memory::*;
use windows::Win32::System::Ole::*;
use windows::Win32::System::Threading::*;
use windows::Win32::System::Variant::VARIANT;
use windows::Win32::UI::Accessibility::*;
use windows::Win32::UI::HiDpi::*;
use windows::Win32::UI::Input::KeyboardAndMouse::*;
use windows::Win32::UI::WindowsAndMessaging::*;

type R<T> = windows::core::Result<T>;
fn ms(t: Instant) -> f64 { (t.elapsed().as_secs_f64() * 100000.0).round() / 100.0 }

// ---- windows and input ----
struct Win { hwnd: HWND, title: String, class: String, pid: u32 }
unsafe extern "system" fn enum_cb(h: HWND, l: LPARAM) -> BOOL {
    let v = &mut *(l.0 as *mut Vec<Win>);
    if IsWindowVisible(h).as_bool() {
        let mut b = [0u16; 512];
        let n = GetWindowTextW(h, &mut b) as usize;
        let title = String::from_utf16_lossy(&b[..n]);
        let n = GetClassNameW(h, &mut b) as usize;
        let class = String::from_utf16_lossy(&b[..n]);
        let mut pid = 0;
        GetWindowThreadProcessId(h, Some(&mut pid));
        v.push(Win { hwnd: h, title, class, pid });
    }
    true.into()
}
fn windows_list() -> Vec<Win> {
    let mut v: Vec<Win> = vec![];
    unsafe { let _ = EnumWindows(Some(enum_cb), LPARAM(&mut v as *mut _ as isize)); }
    v
}
fn image(pid: u32) -> String {
    unsafe {
        let Ok(p) = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid) else { return "?".into() };
        let mut b = [0u16; 1024]; let mut n = 1024;
        let _ = QueryFullProcessImageNameW(p, PROCESS_NAME_WIN32, PWSTR(b.as_mut_ptr()), &mut n);
        let _ = CloseHandle(p);
        String::from_utf16_lossy(&b[..n as usize]).rsplit('\\').next().unwrap_or("").to_string()
    }
}
fn mouse(flags: MOUSE_EVENT_FLAGS, data: i32) {
    let i = INPUT { r#type: INPUT_MOUSE, Anonymous: INPUT_0 { mi: MOUSEINPUT { dx: 0, dy: 0, mouseData: data as u32, dwFlags: flags, time: 0, dwExtraInfo: 0 } } };
    unsafe { SendInput(&[i], std::mem::size_of::<INPUT>() as i32); }
}
fn click(x: i32, y: i32) {
    unsafe { let _ = SetCursorPos(x, y); }
    sleep(Duration::from_millis(80));
    mouse(MOUSEEVENTF_LEFTDOWN, 0); sleep(Duration::from_millis(40)); mouse(MOUSEEVENTF_LEFTUP, 0);
}
fn drag(a: (i32, i32), b: (i32, i32)) {
    unsafe { let _ = SetCursorPos(a.0, a.1); }
    sleep(Duration::from_millis(80));
    mouse(MOUSEEVENTF_LEFTDOWN, 0);
    for i in 1..=20 {
        unsafe { let _ = SetCursorPos(a.0 + (b.0 - a.0) * i / 20, a.1 + (b.1 - a.1) * i / 20); }
        sleep(Duration::from_millis(20));
    }
    mouse(MOUSEEVENTF_LEFTUP, 0);
}
fn vk(s: &str) -> VIRTUAL_KEY {
    match s {
        "ctrl" => VK_CONTROL, "shift" => VK_SHIFT, "alt" => VK_MENU, "home" => VK_HOME, "end" => VK_END, "down" => VK_DOWN,
        "up" => VK_UP, "right" => VK_RIGHT, "esc" => VK_ESCAPE, "enter" => VK_RETURN, "tab" => VK_TAB,
        o => VIRTUAL_KEY(o.to_uppercase().as_bytes()[0] as u16),
    }
}
fn combo(s: &str) {
    let keys: Vec<_> = s.split('+').map(vk).collect();
    let ext = |k: VIRTUAL_KEY| if matches!(k, VK_HOME | VK_END | VK_DOWN | VK_UP | VK_RIGHT) { KEYEVENTF_EXTENDEDKEY } else { KEYBD_EVENT_FLAGS(0) };
    let mk = |k: VIRTUAL_KEY, f: KEYBD_EVENT_FLAGS| INPUT { r#type: INPUT_KEYBOARD, Anonymous: INPUT_0 { ki: KEYBDINPUT { wVk: k, wScan: 0, dwFlags: f | ext(k), time: 0, dwExtraInfo: 0 } } };
    let mut v: Vec<INPUT> = keys.iter().map(|k| mk(*k, KEYBD_EVENT_FLAGS(0))).collect();
    v.extend(keys.iter().rev().map(|k| mk(*k, KEYEVENTF_KEYUP)));
    let n = unsafe { SendInput(&v, std::mem::size_of::<INPUT>() as i32) };
    println!("keys {s} sent={n}/{}", v.len());
    sleep(Duration::from_millis(150));
}
fn clip_read() -> Option<String> {
    unsafe {
        for _ in 0..20 { if OpenClipboard(None).is_ok() { break } sleep(Duration::from_millis(20)); }
        let out = (|| {
            let h = GetClipboardData(13).ok()?;
            let g = HGLOBAL(h.0);
            let p = GlobalLock(g) as *const u16;
            if p.is_null() { return None }
            let mut n = 0; while *p.add(n) != 0 { n += 1 }
            let s = String::from_utf16_lossy(std::slice::from_raw_parts(p, n));
            let _ = GlobalUnlock(g);
            Some(s)
        })();
        let _ = CloseClipboard();
        out
    }
}

// ---- screenshot with rectangles ----
fn shot(path: &str, rects: &[([i32; 4], [u8; 3])]) {
    unsafe {
        let (w, h) = (GetSystemMetrics(SM_CXSCREEN), GetSystemMetrics(SM_CYSCREEN));
        let dc = GetDC(None);
        let mem = CreateCompatibleDC(Some(dc));
        let bmp = CreateCompatibleBitmap(dc, w, h);
        let old = SelectObject(mem, bmp.into());
        let _ = BitBlt(mem, 0, 0, w, h, Some(dc), 0, 0, SRCCOPY | CAPTUREBLT);
        let mut bi = BITMAPINFO::default();
        bi.bmiHeader = BITMAPINFOHEADER { biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32, biWidth: w, biHeight: -h, biPlanes: 1, biBitCount: 32, ..Default::default() };
        let mut px = vec![0u8; (w * h * 4) as usize];
        SelectObject(mem, old);
        GetDIBits(mem, bmp, 0, h as u32, Some(px.as_mut_ptr() as *mut _), &mut bi, DIB_RGB_COLORS);
        let _ = DeleteObject(bmp.into()); let _ = DeleteDC(mem); ReleaseDC(None, dc);
        for (r, c) in rects {
            let mut dot = |x: i32, y: i32| if x >= 0 && y >= 0 && x < w && y < h { let i = ((y * w + x) * 4) as usize; px[i] = c[2]; px[i + 1] = c[1]; px[i + 2] = c[0]; };
            for x in r[0]..r[0] + r[2] { dot(x, r[1]); dot(x, r[1] + r[3] - 1); }
            for y in r[1]..r[1] + r[3] { dot(r[0], y); dot(r[0] + r[2] - 1, y); }
        }
        let mut f = vec![b'B', b'M'];
        f.extend(((54 + px.len()) as u32).to_le_bytes()); f.extend([0; 4]); f.extend(54u32.to_le_bytes()); f.extend(40u32.to_le_bytes());
        f.extend(w.to_le_bytes()); f.extend((-h).to_le_bytes()); f.extend(1u16.to_le_bytes()); f.extend(32u16.to_le_bytes()); f.extend([0; 24]);
        f.extend(px);
        std::fs::write(path, f).unwrap();
    }
}

// ---- UIA ----
fn rects(r: &IUIAutomationTextRange) -> R<Vec<[f64; 4]>> {
    unsafe {
        let sa = r.GetBoundingRectangles()?;
        if sa.is_null() { return Ok(vec![]) }
        let mut out = vec![];
        let n = SafeArrayGetUBound(sa, 1)? - SafeArrayGetLBound(sa, 1)? + 1;
        let mut p: *mut std::ffi::c_void = ptr::null_mut();
        SafeArrayAccessData(sa, &mut p)?;
        let d = std::slice::from_raw_parts(p as *const f64, n.max(0) as usize);
        for c in d.chunks_exact(4) { out.push([c[0], c[1], c[2], c[3]]) }
        let _ = SafeArrayUnaccessData(sa); let _ = SafeArrayDestroy(sa);
        Ok(out)
    }
}
fn text(r: &IUIAutomationTextRange) -> R<String> { unsafe { Ok(String::from_utf16_lossy(&r.GetText(-1)?)) } }
fn variant(v: &VARIANT, uia: &IUIAutomation) -> String {
    unsafe { if let Ok(m) = uia.ReservedMixedAttributeValue() { if v.Anonymous.Anonymous.vt.0 == 13 && v.Anonymous.Anonymous.Anonymous.punkVal.as_ref().map(|u| u.as_raw()) == Some(m.as_raw()) { return "MIXED".into() } }
        if v.Anonymous.Anonymous.vt.0 == 13 { return "NOTSUPPORTED".into() } }
    unsafe { if v.Anonymous.Anonymous.vt.0 == 8 { return v.Anonymous.Anonymous.Anonymous.bstrVal.to_string() } }
    if let Ok(s) = f64::try_from(v) { return format!("{s}") }
    if let Ok(s) = i32::try_from(v) { return format!("{s}") }
    "?".into()
}
fn describe(e: &IUIAutomationElement) -> String {
    unsafe {
        let tp = e.GetCurrentPattern(UIA_TextPatternId).is_ok();
        let tp2 = e.GetCurrentPattern(UIA_TextPattern2Id).is_ok();
        let r = e.CurrentBoundingRectangle().unwrap_or_default();
        format!("type={} class={:?} framework={:?} name={:.40?} pid={} hwnd={:?} text={tp} text2={tp2} rect={},{},{},{}",
            e.CurrentControlType().map(|t| t.0).unwrap_or(0), e.CurrentClassName().unwrap_or_default().to_string(), e.CurrentFrameworkId().unwrap_or_default().to_string(),
            e.CurrentName().unwrap_or_default().to_string(), e.CurrentProcessId().unwrap_or(0), e.CurrentNativeWindowHandle().unwrap_or_default().0, r.left, r.top, r.right, r.bottom)
    }
}
/// The focused element or its nearest ancestor with a TextPattern and a non-empty selection.
fn find(uia: &IUIAutomation, log: bool) -> R<Option<(IUIAutomationElement, IUIAutomationTextPattern, IUIAutomationTextRange, usize)>> {
    unsafe {
        let w = uia.RawViewWalker()?;
        let mut e = uia.GetFocusedElement()?;
        for depth in 0..14 {
            if log { println!("  chain {depth} {}", describe(&e)); }
            if let Ok(p) = e.GetCurrentPatternAs::<IUIAutomationTextPattern>(UIA_TextPatternId) {
                match p.GetSelection() {
                    Ok(a) => {
                        let n = a.Length()?;
                        if log { println!("  chain {depth} GetSelection ranges={n}"); }
                        for i in 0..n { let r = a.GetElement(i)?; if !text(&r)?.is_empty() { return Ok(Some((e, p, r, depth))) } }
                    }
                    Err(x) => if log { println!("  chain {depth} GetSelection err {x}") },
                }
            }
            match w.GetParentElement(&e) { Ok(p) => e = p, Err(_) => break }
        }
        Ok(None)
    }
}
/// Every element of the window with a TextPattern: its selection, and where the copied text is found in it.
fn deep(uia: &IUIAutomation, h: HWND, out: &str) {
    combo("ctrl+c"); sleep(Duration::from_millis(400));
    let copied = clip_read().unwrap_or_default();
    let needle = copied.split(['\r', '\n']).map(str::trim).find(|l| l.split(' ').count() > 2).unwrap_or("").split(' ').take(4).collect::<Vec<_>>().join(" ");
    println!("DEEP copied needle {needle:?}");
    let run = || -> R<()> { unsafe {
        let q = Instant::now();
        let w = uia.ElementFromHandle(h)?;
        let c = uia.CreatePropertyCondition(UIA_IsTextPatternAvailablePropertyId, &VARIANT::from(true))?;
        let all = w.FindAll(TreeScope_Subtree, &c)?;
        println!("DEEP {} text elements in {}ms", all.Length()?, ms(q));
        for i in 0..all.Length()?.min(25) {
            let e = all.GetElement(i)?;
            let Ok(p) = e.GetCurrentPatternAs::<IUIAutomationTextPattern>(UIA_TextPatternId) else { continue };
            let sel = p.GetSelection().and_then(|a| if a.Length()? > 0 { text(&a.GetElement(0)?) } else { Ok("<none>".into()) });
            let q = Instant::now();
            let f = if needle.is_empty() { Ok(vec![]) } else { p.DocumentRange().and_then(|d| d.FindText(&BSTR::from(needle.as_str()), false, false)).and_then(|r| { for n in 0..20 { let v = rects(&r)?; if !v.is_empty() { println!("DEEP rects on try {n}"); return Ok(v) } sleep(Duration::from_millis(50)); } Ok(vec![]) }) };
            println!("DEEP {i} {} sel={:.60?} find={f:?} {}ms", describe(&e), sel, ms(q));
            if let Ok(f) = f { if !f.is_empty() { shot(&format!("{out}-find.bmp"), &f.iter().map(|r| (ir(r), [255, 0, 0])).collect::<Vec<_>>()); } }
        }
        Ok(())
    } };
    if let Err(e) = run() { println!("DEEP error {e}") }
}
fn norm(s: &str) -> String { s.replace("\r\n", "\n").replace('\r', "\n").replace('\u{a0}', " ").replace('\u{fffc}', "") }
fn count(s: &str, m: &str) -> i32 {
    (match m {
        "utf16" => s.encode_utf16().count(),
        "utf16_crlf1" => s.replace("\r\n", "\n").encode_utf16().count(),
        "codepoint_crlf1" => s.replace("\r\n", "\n").chars().count(),
        _ => s.graphemes(true).count(),
    }) as i32
}
fn sub(sel: &IUIAutomationTextRange, from: i32, len: i32) -> R<IUIAutomationTextRange> {
    unsafe {
        let r = sel.Clone()?;
        r.MoveEndpointByRange(TextPatternRangeEndpoint_End, sel, TextPatternRangeEndpoint_Start)?;
        // the end first: moving the start past the end drags the end along anyway
        r.MoveEndpointByUnit(TextPatternRangeEndpoint_End, TextUnit_Character, from + len)?;
        r.MoveEndpointByUnit(TextPatternRangeEndpoint_Start, TextUnit_Character, from)?;
        Ok(r)
    }
}
fn squash(s: &str) -> String { s.chars().filter(|c| !c.is_whitespace() && *c != '\u{fffc}').collect() }
/// Moves `end` of `r` until its text is `target` (whitespace apart), checking what the app gives.
fn settle(r: &IUIAutomationTextRange, target: &str, end: TextPatternRangeEndpoint) -> R<bool> {
    let want = squash(target);
    let out = if end == TextPatternRangeEndpoint_End { 1 } else { -1 };
    for _ in 0..10 {
        let t = text(r)?; let got = squash(&t);
        let d = want.graphemes(true).count() as i32 - got.graphemes(true).count() as i32;
        let edge = if out == 1 { t.chars().last() } else { t.chars().next() };
        let by = if got == want { if edge.map_or(false, char::is_whitespace) { -1 } else { return Ok(true) } } else if d != 0 { d } else if got.len() < want.len() { 1 } else { -1 };
        unsafe { if r.MoveEndpointByUnit(end, TextUnit_Character, by * out)? == 0 { return Ok(false) } }
    }
    Ok(false)
}
/// The words in order: each one stepped from the end of the one before, checked against the text.
fn walk(sel: &IUIAutomationTextRange, raw: &str, words: &[(usize, &str)], lat: &mut Vec<f64>) -> Vec<Option<IUIAutomationTextRange>> {
    let mut out = vec![]; let mut at = 0;
    let Ok(cur) = sel.clone_range() else { return out };
    for (i, w) in words {
        let q = Instant::now();
        let step = || -> R<Option<IUIAutomationTextRange>> { unsafe {
            cur.MoveEndpointByRange(TextPatternRangeEndpoint_End, &cur, TextPatternRangeEndpoint_Start)?;
            cur.MoveEndpointByUnit(TextPatternRangeEndpoint_End, TextUnit_Character, count(&raw[at..i + w.len()], "grapheme"))?;
            if !settle(&cur, &raw[at..i + w.len()], TextPatternRangeEndpoint_End)? { return Ok(None) }
            let r = cur.Clone()?;
            r.MoveEndpointByRange(TextPatternRangeEndpoint_Start, &cur, TextPatternRangeEndpoint_End)?;
            r.MoveEndpointByUnit(TextPatternRangeEndpoint_Start, TextUnit_Character, -count(w, "grapheme"))?;
            if !settle(&r, w, TextPatternRangeEndpoint_Start)? { return Ok(None) }
            cur.MoveEndpointByRange(TextPatternRangeEndpoint_Start, &r, TextPatternRangeEndpoint_End)?;
            Ok(Some(r))
        } };
        match step() { Ok(Some(r)) => { at = i + w.len(); out.push(Some(r)) } x => { if out.iter().filter(|o| o.is_none()).count() < 3 { println!("  walk lost at {w:?}: {:?} cur={:?}", x.err(), text(&cur)); } out.push(None) } }
        lat.push(ms(q));
    }
    out
}
trait CloneRange { fn clone_range(&self) -> R<IUIAutomationTextRange>; }
impl CloneRange for IUIAutomationTextRange { fn clone_range(&self) -> R<IUIAutomationTextRange> { unsafe { self.Clone() } } }
fn stats(v: &mut Vec<f64>) -> String {
    if v.is_empty() { return "none".into() }
    v.sort_by(|a, b| a.total_cmp(b));
    format!("n={} median={}ms p95={}ms max={}ms", v.len(), v[v.len() / 2], v[(v.len() * 95 / 100).min(v.len() - 1)], v[v.len() - 1])
}
fn ir(r: &[f64; 4]) -> [i32; 4] { [r[0].round() as i32, r[1].round() as i32, r[2].round() as i32, r[3].round() as i32] }

fn make(timeouts: Option<(u32, u32)>) -> R<IUIAutomation> {
    unsafe {
        let u: IUIAutomation2 = CoCreateInstance(&CUIAutomation8, None, CLSCTX_INPROC_SERVER)?;
        println!("default timeouts connection={}ms transaction={}ms", u.ConnectionTimeout()?, u.TransactionTimeout()?);
        if let Some((c, t)) = timeouts { u.SetConnectionTimeout(c)?; u.SetTransactionTimeout(t)?; println!("timeouts set to {}ms {}ms", u.ConnectionTimeout()?, u.TransactionTimeout()?); }
        u.cast()
    }
}
fn integrity(lower: bool) {
    unsafe {
        let mut t = HANDLE::default();
        OpenProcessToken(GetCurrentProcess(), TOKEN_ADJUST_DEFAULT | TOKEN_QUERY, &mut t).unwrap();
        if lower {
            let mut sid = [0u32; 17]; let mut n = 68;
            CreateWellKnownSid(WinMediumLabelSid, None, Some(PSID(sid.as_mut_ptr() as *mut _)), &mut n).unwrap();
            let l = TOKEN_MANDATORY_LABEL { Label: SID_AND_ATTRIBUTES { Sid: PSID(sid.as_mut_ptr() as *mut _), Attributes: 0x20 } };
            println!("lower to medium: {:?}", SetTokenInformation(t, TokenIntegrityLevel, &l as *const _ as *const _, std::mem::size_of_val(&l) as u32 + n));
        }
        let mut b = [0u64; 32]; let mut n = 0;
        GetTokenInformation(t, TokenIntegrityLevel, Some(b.as_mut_ptr() as *mut _), 256, &mut n).unwrap();
        let l = &*(b.as_ptr() as *const TOKEN_MANDATORY_LABEL);
        println!("EnableLUA see log; own integrity rid=0x{:x}", *GetSidSubAuthority(l.Label.Sid, 0));
    }
}

fn main() {
    let mut a: HashMap<String, String> = HashMap::new();
    let v: Vec<String> = std::env::args().skip(1).collect();
    for c in v.chunks(2) { a.insert(c[0].trim_start_matches("--").into(), c.get(1).cloned().unwrap_or_default()); }
    let s = |k: &str| a.get(k).cloned().unwrap_or_default();
    let nums = |k: &str| -> Vec<i32> { s(k).split(',').filter_map(|x| x.parse().ok()).collect() };
    let out = s("out");
    println!("==== {out}");
    if s("medium") == "1" {
        // a child, so its token is medium from its first window call on
        integrity(true);
        let mut v = v.clone(); let i = v.iter().position(|x| x == "--medium").unwrap(); v[i + 1] = "2".into();
        let r = std::process::Command::new(std::env::current_exe().unwrap()).args(&v).output().unwrap();
        println!("{}{}", String::from_utf8_lossy(&r.stdout), String::from_utf8_lossy(&r.stderr)); return
    }
    integrity(false);
    unsafe { let _ = SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2); }
    let (title, class) = (s("title").to_lowercase(), s("class").to_lowercase());
    let start = Instant::now();
    let win = loop {
        let l = windows_list();
        if let Some(w) = l.into_iter().find(|w| w.title.to_lowercase().contains(&title) && w.class.to_lowercase().contains(&class) && (!title.is_empty() || !class.is_empty())) { break w }
        if start.elapsed() > Duration::from_secs(60) {
            for w in windows_list() { println!("  window {:?} {:?} {}", w.title, w.class, image(w.pid)); }
            shot(&format!("{out}-nowindow.bmp"), &[]);
            println!("RESULT harness: window not found"); std::process::exit(3)
        }
        sleep(Duration::from_millis(300));
    };
    println!("window {:?} class {:?} {}", win.title, win.class, image(win.pid));
    let wait = |k: &str, d: u64| sleep(Duration::from_millis(s(k).parse().unwrap_or(d)));
    if !a.contains_key("again") {
        wait("settle", 3000);
        unsafe {
            let _ = ShowWindow(win.hwnd, SW_RESTORE);
            let _ = SetWindowPos(win.hwnd, Some(HWND_TOP), 20, 10, 860, 690, SWP_SHOWWINDOW);
            combo("alt");
            let _ = SetForegroundWindow(win.hwnd);
            for _ in 0..5 { sleep(Duration::from_millis(500)); if GetForegroundWindow() == win.hwnd { break } combo("esc"); let _ = SetForegroundWindow(win.hwnd); }
        }
        sleep(Duration::from_millis(700));
    }
    let mut wr = RECT::default(); unsafe { let _ = GetWindowRect(win.hwnd, &mut wr); }
    println!("window rect {wr:?} dpi {}", unsafe { GetDpiForWindow(win.hwnd) });
    let c = nums("click"); if c.len() == 2 { click(wr.left + c[0], wr.top + c[1]); sleep(Duration::from_millis(500)); }
    let c = nums("drag"); if c.len() == 4 { drag((wr.left + c[0], wr.top + c[1]), (wr.left + c[2], wr.top + c[3])); }
    for k in s("keys").split_whitespace() { combo(k) }
    wait("wait", 700);
    unsafe { println!("foreground is target: {}", GetForegroundWindow() == win.hwnd); }
    shot(&format!("{out}-before.bmp"), &[]);
    if a.contains_key("medium") {
        unsafe { println!("control PostMessage to the target: {:?}", PostMessageW(Some(win.hwnd), WM_APP, WPARAM(0), LPARAM(0))); }
    }
    unsafe { CoInitializeEx(None, COINIT_MULTITHREADED).unwrap(); }
    let t0 = Instant::now();
    let to = nums("timeout");
    let uia = make(if to.len() == 2 { Some((to[0] as u32, to[1] as u32)) } else { None }).unwrap();
    println!("create {}ms", ms(t0));
    // an app that stops answering, before and after the element is known
    if a.contains_key("hang") {
        let held = find(&uia, false);
        println!("before the hang: found={}", matches!(held, Ok(Some(_))));
        std::fs::write(s("hang"), "x").unwrap();
        sleep(Duration::from_millis(1500));
        let t = Instant::now(); let r = unsafe { uia.GetFocusedElement() }; println!("HANG GetFocusedElement {}ms {:?}", ms(t), r.as_ref().err());
        if let Ok(e) = r { let t = Instant::now(); let r = unsafe { e.GetCurrentPatternAs::<IUIAutomationTextPattern>(UIA_TextPatternId) }; println!("HANG GetCurrentPattern {}ms {:?}", ms(t), r.err()); }
        if let Ok(Some((_, p, r, _))) = held {
            let t = Instant::now(); let x = unsafe { p.GetSelection() }; println!("HANG GetSelection {}ms {:?}", ms(t), x.err());
            let t = Instant::now(); let x = rects(&r); println!("HANG GetBoundingRectangles {}ms {:?}", ms(t), x);
        }
        let t = Instant::now(); let r = unsafe { uia.ElementFromHandle(win.hwnd) }; println!("HANG ElementFromHandle {}ms {:?}", ms(t), r.err());
        let t = Instant::now(); let x = unsafe { SendMessageTimeoutW(win.hwnd, WM_NULL, WPARAM(0), LPARAM(0), SMTO_ABORTIFHUNG, 100, None) }; println!("HANG WM_NULL probe {}ms answered={}", ms(t), x.0 != 0);
        return
    }
    // warm up
    let mut last = String::new(); let mut hit = None;
    let limit = Duration::from_millis(s("warm").parse().unwrap_or(15000));
    let mut first = true;
    let expect = s("has");
    while t0.elapsed() < limit {
        let t = Instant::now();
        let state = match find(&uia, first) {
            Err(e) => format!("error {e}"),
            Ok(None) => "no element with a selection".into(),
            Ok(Some(f)) => {
                let tx = text(&f.2).unwrap_or_default();
                let rc = rects(&f.2).unwrap_or_default();
                let st = format!("selection found depth={} contains_expected={} rects={}", f.3, tx.contains(&expect), !rc.is_empty());
                if tx.contains(&expect) && !rc.is_empty() { hit = Some(f); }
                st
            }
        };
        if state != last { println!("WARM t={}ms (query {}ms) {state}", ms(t0), ms(t)); last = state; }
        first = false;
        if hit.is_some() { break }
        sleep(Duration::from_millis(50));
    }
    let sel_ok = hit.is_some();
    if !sel_ok { println!("RESULT no usable selection"); let _ = find(&uia, true); deep(&uia, win.hwnd, &out); hit = find(&uia, false).ok().flatten(); }
    if let Some((el, pat, sel, _)) = hit {
        println!("element {}", describe(&el));
        let raw = text(&sel).unwrap_or_default();
        println!("selection utf16={} text={:.200?}", raw.encode_utf16().count(), raw);
        let mut lat = vec![]; for _ in 0..20 { let t = Instant::now(); let _ = find(&uia, false); lat.push(ms(t)); } println!("LAT focused+pattern+selection+text {}", stats(&mut lat));
        unsafe {
            println!("rangefrompoint/caret: text2 caret={:?}", el.GetCurrentPatternAs::<IUIAutomationTextPattern2>(UIA_TextPattern2Id).and_then(|p| { let mut b = BOOL(0); let r = p.GetCaretRange(&mut b)?; Ok((b.0, rects(&r)?)) }));
        }
        // words of the selection, offsets relative to its start
        let mut words: Vec<(usize, &str)> = vec![];
        for (i, w) in raw.split_word_bound_indices() { if w.chars().any(|c| c.is_alphanumeric() || c as u32 > 0x1f000) { words.push((i, w)) } }
        let total = words.len(); words.truncate(90);
        let t = Instant::now();
        let mut best = ("none", 0usize);
        for m in ["utf16", "utf16_crlf1", "codepoint_crlf1", "grapheme"] {
            let (mut ok, mut done, mut lm, mut lt) = (0, 0, vec![], vec![]); let mut miss = vec![];
            for (i, w) in &words {
                if t.elapsed() > Duration::from_secs(60) { break }
                done += 1;
                let q = Instant::now();
                if let Ok(r) = sub(&sel, count(&raw[..*i], m), count(w, m)) {
                    lm.push(ms(q)); let q = Instant::now(); let got = text(&r).unwrap_or_default(); lt.push(ms(q));
                    if got == **w { ok += 1 } else if miss.len() < 4 { miss.push(format!("{w:?}->{got:?}")) }
                }
            }
            println!("OFFSETS {m}: exact {ok}/{done} (of {total} words) move {} | gettext {} | misses {miss:?}", stats(&mut lm), stats(&mut lt));
            if ok > best.1 { best = (m, ok) }
        }
        // incremental, by the word unit and by FindText
        unsafe {
            let q = Instant::now(); let mut got = vec![];
            if let Ok(r) = sel.Clone() {
                let _ = r.MoveEndpointByRange(TextPatternRangeEndpoint_End, &sel, TextPatternRangeEndpoint_Start);
                let _ = r.ExpandToEnclosingUnit(TextUnit_Word);
                for _ in 0..24 { got.push(text(&r).unwrap_or_default()); if r.Move(TextUnit_Word, 1).unwrap_or(0) == 0 { break } }
            }
            println!("WORDWALK {} steps {}ms {got:?}", got.len(), ms(q));
            let (mut ok, mut lf) = (0, vec![]); let cur = sel.Clone().unwrap();
            for (_, w) in words.iter().take(60) {
                let q = Instant::now();
                let f = cur.FindText(&BSTR::from(*w), false, false); lf.push(ms(q));
                if let Ok(f) = f { if text(&f).unwrap_or_default() == **w { ok += 1; let _ = cur.MoveEndpointByRange(TextPatternRangeEndpoint_Start, &f, TextPatternRangeEndpoint_End); } }
            }
            println!("FINDTEXT in order {ok}/{} {}", words.len().min(60), stats(&mut lf));
        }
        // rectangles
        let mut lw = vec![]; let walked = walk(&sel, &raw, &words, &mut lw);
        println!("WALK exact {}/{} per word {}", walked.iter().filter(|o| o.is_some()).count(), words.len(), stats(&mut lw));
        let mut ranges = vec![]; let (mut lr, mut empty) = (vec![], 0); let mut marks = vec![];
        for (n, ((_, w), r)) in words.iter().zip(walked).enumerate() {
            let Some(r) = r else { continue };
            let q = Instant::now(); let rc = rects(&r); lr.push(ms(q));
            match rc { Ok(rc) if !rc.is_empty() => { if n < 30 { println!("  rect {w:?} {:?}", rc.iter().map(ir).collect::<Vec<_>>()) }
                    for x in &rc { marks.push((ir(x), if n % 2 == 0 { [255, 0, 0] } else { [0, 0, 255] })) } }
                _ => empty += 1 }
            ranges.push(((*w).to_string(), r));
        }
        println!("RECTS words={} empty={empty} {}", ranges.len(), stats(&mut lr));
        shot(&format!("{out}-words.bmp"), &marks);
        let q = Instant::now(); let l = rects(&sel).unwrap_or_default(); println!("LINES whole selection rects={} {}ms first={:?}", l.len(), ms(q), l.iter().take(12).map(ir).collect::<Vec<_>>());
        unsafe {
            for n in [0usize, 5, 20] { if let Some((w, r)) = ranges.get(n) {
                let q = Instant::now(); let mut o = String::new();
                for (k, id) in [("name", UIA_FontNameAttributeId), ("size", UIA_FontSizeAttributeId), ("weight", UIA_FontWeightAttributeId), ("italic", UIA_IsItalicAttributeId), ("color", UIA_ForegroundColorAttributeId), ("bg", UIA_BackgroundColorAttributeId)] {
                    o += &format!("{k}={} ", match r.GetAttributeValue(id) { Ok(v) => variant(&v, &uia), Err(e) => format!("err {e}") });
                }
                println!("FONT {w:?} {o} {}ms for 6", ms(q));
                if let Some(rc) = rects(r).ok().and_then(|v| v.first().copied()) {
                    let p = POINT { x: (rc[0] + rc[2] / 2.0) as i32, y: (rc[1] + rc[3] / 2.0) as i32 };
                    let q = Instant::now(); let f = pat.RangeFromPoint(p).and_then(|r| { r.ExpandToEnclosingUnit(TextUnit_Word)?; text(&r) });
                    println!("RANGEFROMPOINT {w:?} -> {f:?} {}ms", ms(q));
                }
            } }
        }
        // scroll by wheel over the window, the same range objects again
        let wheel: i32 = s("wheel").parse().unwrap_or(1);
        if wheel > 0 {
            unsafe { let _ = SetCursorPos(wr.left + 420, wr.top + 400); }
            sleep(Duration::from_millis(100));
            // how long the rectangles take to follow
            let probe = ranges.get(ranges.len() / 2).map(|(_, r)| r.clone()); let was = probe.as_ref().and_then(|r| rects(r).ok());
            let q = Instant::now(); for _ in 0..wheel { mouse(MOUSEEVENTF_WHEEL, -120); sleep(Duration::from_millis(5)); } let mut moves = vec![]; let mut prev = was;
            while q.elapsed() < Duration::from_millis(1500) { let n = probe.as_ref().and_then(|r| rects(r).ok()); if n != prev { moves.push(ms(q)); prev = n; } sleep(Duration::from_millis(10)); }
            println!("SCROLL rectangle changes at ms {:?}", moves);
            let (mut marks, mut e, mut stale) = (vec![], 0, 0);
            for (n, (w, r)) in ranges.iter().enumerate() {
                if text(r).unwrap_or_default() != *w { stale += 1 }
                match rects(r) { Ok(rc) if !rc.is_empty() => for x in &rc { if n < 3 { println!("  after scroll {w:?} {:?}", ir(x)) } marks.push((ir(x), if n % 2 == 0 { [255, 0, 0] } else { [0, 0, 255] })) }, _ => { if n < 3 { println!("  after scroll {w:?} EMPTY") } e += 1 } }
            }
            println!("SCROLL words={} empty={e} text_changed={stale}", ranges.len());
            shot(&format!("{out}-scrolled.bmp"), &marks);
            for _ in 0..wheel { mouse(MOUSEEVENTF_WHEEL, 120); sleep(Duration::from_millis(60)); }
        }
        // the same as a copy?
        if !a.contains_key("nocopy") {
            let seq = unsafe { GetClipboardSequenceNumber() };
            combo("ctrl+c"); sleep(Duration::from_millis(400));
            if unsafe { GetClipboardSequenceNumber() } == seq { println!("COPY clipboard did not change"); }
            else if let Some(c) = clip_read() {
                let (x, y) = (norm(&raw), norm(&c));
                println!("COPY raw_equal={} normalized_equal={} trimmed_equal={} nows_equal={} uia_len={} copy_len={}", raw == c, x == y, x.trim() == y.trim(),
                    x.split_whitespace().collect::<String>() == y.split_whitespace().collect::<String>(), x.chars().count(), y.chars().count());
                if x != y { let k = x.chars().zip(y.chars()).take_while(|(a, b)| a == b).count(); println!("  first difference at {k}: uia {:?} copy {:?}", x.chars().skip(k.saturating_sub(15)).take(50).collect::<String>(), y.chars().skip(k.saturating_sub(15)).take(50).collect::<String>()); }
            }
        }
        println!("RESULT selection={sel_ok} best={}:{}/{} empty_rects={empty}", best.0, best.1, words.len());
    } else if !a.contains_key("nocopy") {
        let seq = unsafe { GetClipboardSequenceNumber() }; combo("ctrl+c"); sleep(Duration::from_millis(400));
        println!("COPY without UIA: clipboard changed={} text={:.80?}", unsafe { GetClipboardSequenceNumber() } != seq, clip_read());
    }
}

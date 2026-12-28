import AppKit
import QuartzCore
import Vision
// Plays a list of steps on the screen like a person: a moving cursor, clicks on what it reads, keys, scroll.
let out = CommandLine.arguments[2], start = Date(timeIntervalSince1970: Double(CommandLine.arguments[3])!)
func log(_ s: String) { print(String(format: "%6.1f  ", Date().timeIntervalSince(start)) + s); fflush(stdout) }
// What the hand does, in the time of the host clock: the cursor and the keys are drawn later from it.
let events = ProcessInfo.processInfo.environment["EV"].flatMap { p -> UnsafeMutablePointer<FILE>? in fopen(p, "w") }
func now() -> Double { CACurrentMediaTime() }
func ev(_ s: String) { if let f = events { fputs(s + "\n", f); fflush(f) } }
func sh(_ c: String) { let p = Process(); p.executableURL = URL(fileURLWithPath: "/bin/bash"); p.arguments = ["-c", c]; try? p.run(); p.waitUntilExit() }
var at = CGEvent(source: nil)!.location
func post(_ k: CGEventType, _ p: CGPoint, _ n: Int64 = 1) {
  let e = CGEvent(mouseEventSource: nil, mouseType: k, mouseCursorPosition: p, mouseButton: .left)!
  e.setIntegerValueField(.mouseEventClickState, value: n); e.post(tap: .cghidEventTap)
}
func glide(_ to: CGPoint, drag: Bool = false) {
  let t0 = now(), from = at, d = hypot(to.x - from.x, to.y - from.y), n = max(12, Int(min(1.0, 0.35 + d / 1400) * 60))
  for i in 1...n { let t = Double(i) / Double(n), e = t * t * (3 - 2 * t)
    at = CGPoint(x: from.x + (to.x - from.x) * e, y: from.y + (to.y - from.y) * e)
    post(drag ? .leftMouseDragged : .mouseMoved, at); usleep(16_000) }
  ev("m \(t0) \(now()) \(from.x) \(from.y) \(to.x) \(to.y)")
}
func press(_ n: Int64 = 1) { for i in 1...n { ev("c \(now()) \(at.x) \(at.y)"); post(.leftMouseDown, at, i); usleep(60_000); post(.leftMouseUp, at, i); usleep(70_000) } }
let s = CGDisplayBounds(CGMainDisplayID())
struct Seen { let text: String; let o: VNRecognizedText; let box: CGRect }
func read() -> [Seen] {
  sh("screencapture -x -m /tmp/mao.png")
  guard let i = NSImage(contentsOfFile: "/tmp/mao.png")?.cgImage(forProposedRect: nil, context: nil, hints: nil) else { return [] }
  let r = VNRecognizeTextRequest(); r.recognitionLevel = .accurate; r.recognitionLanguages = ["pt-BR"]; r.usesLanguageCorrection = false
  try? VNImageRequestHandler(cgImage: i).perform([r])
  return (r.results ?? []).compactMap { o in o.topCandidates(1).first.map { Seen(text: $0.string, o: $0, box: o.boundingBox) } }
}
func point(_ b: CGRect) -> CGPoint { CGPoint(x: b.midX * s.width, y: (1 - b.midY) * s.height) }
// The switch of a row sits at the right side of the window of that app.
func right(_ app: String) -> Double? {
  let all = CGWindowListCopyWindowInfo([.optionOnScreenOnly], kCGNullWindowID) as? [[String: Any]] ?? []
  let w = all.filter { ($0[kCGWindowOwnerName as String] as? String ?? "").contains(app) && $0[kCGWindowLayer as String] as? Int == 0 }
  return w.compactMap { ($0[kCGWindowBounds as String] as? NSDictionary).flatMap { CGRect(dictionaryRepresentation: $0) } }.max { $0.width < $1.width }.map { Double($0.maxX) - 42 }
}
func find(_ spec: String, _ o: [String: String], _ secs: Double) -> CGPoint? {
  let end = Date().addingTimeInterval(secs), exact = spec.hasPrefix("="), w = (exact ? String(spec.dropFirst()) : spec).lowercased()
  repeat {
    let all = read(); var hits: [CGPoint] = []
    for t in all { let l = t.text.lowercased().trimmingCharacters(in: CharacterSet.alphanumerics.inverted)
      if exact ? l == w : l.contains(w), let r = t.text.range(of: exact ? w : spec, options: .caseInsensitive) {
        hits.append(point((try? t.o.boundingBox(for: r))??.boundingBox ?? t.box)) } }
    if let v = o["minx"].flatMap(Double.init) { hits = hits.filter { $0.x > v } }
    if let n = o["maxy"].flatMap(Double.init) { hits = hits.filter { $0.y < n } }
    if let v = o["maxx"].flatMap(Double.init) { hits = hits.filter { $0.x < v } }
    if let v = o["miny"].flatMap(Double.init) { hits = hits.filter { $0.y > v } }
    if let n = o["near"], let a = all.first(where: { $0.text.lowercased().contains(n.lowercased()) }) { let y = point(a.box).y; hits.sort { abs($0.y - y) < abs($1.y - y) } }
    else { hits.sort { $0.y < $1.y } }
    if let p = o["last"] != nil ? hits.last : hits.first {
      return CGPoint(x: o["edge"].flatMap(right) ?? o["x"].flatMap(Double.init) ?? (p.x + (Double(o["dx"] ?? "") ?? 0)), y: p.y + (Double(o["dy"] ?? "") ?? 0)) }
    usleep(300_000)
  } while Date() < end
  return nil
}
let codes: [String: CGKeyCode] = ["s": 1, "space": 49, "return": 36, "a": 0, "l": 37, "w": 13, "n": 45, "t": 17, "h": 4, "down": 125, "up": 126, "end": 119, "esc": 53, "right": 124, "m": 46, "r": 15, "i": 34, "tab": 48]
let mods: [String: (CGKeyCode, CGEventFlags)] = ["opt": (58, .maskAlternate), "shift": (56, .maskShift), "cmd": (55, .maskCommand), "ctrl": (59, .maskControl)]
func chord(_ c: String, _ hold: () -> Void) {
  let parts = c.components(separatedBy: "+"), ms = parts.dropLast().map { mods[$0]! }, k = codes[parts.last!]!; var f: CGEventFlags = []
  func e(_ code: CGKeyCode, _ d: Bool) { let e = CGEvent(keyboardEventSource: nil, virtualKey: code, keyDown: d)!; e.flags = f; e.post(tap: .cghidEventTap); usleep(40_000) }
  for m in ms { f.insert(m.1); e(m.0, true) }
  e(k, true); hold(); e(k, false)
  for m in ms.reversed() { f.remove(m.1); e(m.0, false) }
}
var failed = 0
for raw in try! String(contentsOfFile: CommandLine.arguments[1], encoding: .utf8).components(separatedBy: "\n") where !raw.isEmpty && !raw.hasPrefix("#") {
  let soft = raw.hasPrefix("?"), a = (soft ? String(raw.dropFirst()) : raw).components(separatedBy: "|"), arg = a.count > 1 ? a[1] : ""
  var o: [String: String] = [:]; for x in a.dropFirst(2) { let kv = x.components(separatedBy: "="); o[kv[0]] = kv.count > 1 ? kv[1] : "" }
  let secs = Double(o["in"] ?? "") ?? 20
  func miss(_ w: String) { failed += soft ? 0 : 1; log("MISS \(raw)"); sh("screencapture -x -m '\(out)/miss-\(failed)-\(w.prefix(14).filter { $0.isLetter }).png'"); print("      " + read().map(\.text).joined(separator: " / ")); if !soft && ProcessInfo.processInfo.environment["STRICT"] != nil { exit(1) } }
  switch a[0] {
  case "mark": log("## " + arg); ev("t \(now()) \(arg)")
  case "sleep": usleep(UInt32(Double(arg)! * 1e6))
  case "sh": sh(arg)
  case "shot": sh("screencapture -x -m '\(out)/\(arg).png'")
  case "key": ev("k \(now()) \(arg)"); chord(arg) { usleep(70_000) }; ev("K \(now())"); log("key \(arg)")
  case "hold": log("hold \(arg)"); ev("k \(now()) \(arg)"); chord(arg) { usleep(900_000); sh(a[2]); usleep(700_000) }; ev("K \(now())"); log("released")
  case "type": for c in arg { var u = Array(String(c).utf16); for d in [true, false] { let e = CGEvent(keyboardEventSource: nil, virtualKey: 0, keyDown: d)!; e.flags = []; e.keyboardSetUnicodeString(stringLength: u.count, unicodeString: &u); e.post(tap: .cghidEventTap) }; usleep(55_000) }
  case "scroll": let total = Double(arg)!, n = Int(abs(total) / 7) + 1; for _ in 0..<n { CGEvent(scrollWheelEvent2Source: nil, units: .pixel, wheelCount: 1, wheel1: Int32(total > 0 ? 7 : -7), wheel2: 0, wheel3: 0)!.post(tap: .cghidEventTap); usleep(16_000) }
  case "go": let v = arg.components(separatedBy: ",").map { Double($0)! }; glide(CGPoint(x: v[0], y: v[1]))
  case "at": let v = arg.components(separatedBy: ",").map { Double($0)! }; glide(CGPoint(x: v[0], y: v[1])); usleep(250_000); press(); log("at \(arg)")
  case "wait": ev("w \(now())"); if find(arg, o, secs) == nil { miss(arg) } else { log("saw \(arg)") }
  case "move", "click", "double", "triple":
    guard let p = find(arg, o, secs) else { miss(arg); continue }
    glide(p); usleep(250_000); if a[0] != "move" { press(a[0] == "click" ? 1 : a[0] == "double" ? 2 : 3) }; log("\(a[0]) \(arg) @\(Int(p.x)),\(Int(p.y))")
  case "drag":
    guard let p = find(arg, o, secs) else { miss(arg); continue }
    glide(p); usleep(300_000); ev("d \(now())"); post(.leftMouseDown, at); usleep(350_000)
    if let to = o["to"]?.components(separatedBy: ",").compactMap(Double.init), to.count == 2 { glide(CGPoint(x: to[0], y: to[1]), drag: true) } else if let q = find(o["to"] ?? "", ["dy": o["dy"] ?? "0"], 5) { glide(q, drag: true) }
    usleep(500_000); post(.leftMouseUp, at); ev("u \(now())"); log("drag \(arg) -> \(at)")
  default: log("? \(raw)")
  }
}
log("end, \(failed) missed"); exit(failed == 0 ? 0 : 1)

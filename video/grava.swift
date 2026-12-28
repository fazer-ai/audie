import AVFoundation
import ScreenCaptureKit
// Records the main screen without the cursor, and the sound of the system, until SIGINT: grava <file.mov>.
// Nothing is dropped between the two, and every frame keeps the time of the host clock.
final class Rec: NSObject, SCStreamOutput, SCStreamDelegate {
  let w: AVAssetWriter, v: AVAssetWriterInput, name: String, sound: UnsafeMutablePointer<FILE>
  var t0: CMTime?, last = CMTime.zero, n = 0, lost = 0, held: [CMSampleBuffer] = []
  init(_ f: String) throws {
    name = f; try? FileManager.default.removeItem(atPath: f); sound = fopen(f + ".f32", "w")
    w = try AVAssetWriter(url: URL(fileURLWithPath: f), fileType: .mov); w.movieFragmentInterval = CMTime(value: 5, timescale: 1)
    v = AVAssetWriterInput(mediaType: .video, outputSettings: [AVVideoCodecKey: AVVideoCodecType.h264, AVVideoWidthKey: 2560, AVVideoHeightKey: 1440, AVVideoCompressionPropertiesKey: [AVVideoAverageBitRateKey: 40_000_000, AVVideoMaxKeyFrameIntervalKey: 60, AVVideoAllowFrameReorderingKey: false]])
    v.expectsMediaDataInRealTime = true; w.add(v); super.init()
  }
  func drain() { while v.isReadyForMoreMediaData, !held.isEmpty { if v.append(held.removeFirst()) { n += 1 } else { lost += 1 } } }
  func stream(_ s: SCStream, didOutputSampleBuffer b: CMSampleBuffer, of k: SCStreamOutputType) {
    let t = CMSampleBufferGetPresentationTimeStamp(b)
    if k == .screen {
      guard CMSampleBufferGetImageBuffer(b) != nil, t > last else { return }; last = t
      if t0 == nil { t0 = t; w.startWriting(); w.startSession(atSourceTime: t); try? "\(t.seconds)".write(toFile: name + ".t0", atomically: true, encoding: .utf8) }
      held.append(b); drain(); if held.count > 5 { held.removeFirst(); lost += 1 }
    } else if k == .audio, let z = t0, t >= z {
      // Each piece of sound goes to its own time in the file, so a late one never moves the others.
      let at = Int(((t - z).seconds * 48000).rounded())
      try? b.withAudioBufferList { l, _ in
        let c = l.map { UnsafeBufferPointer<Float>($0) }; guard c.count == 2 else { return }
        var x = [Float](repeating: 0, count: c[0].count * 2); for i in 0..<c[0].count { x[2 * i] = c[0][i]; x[2 * i + 1] = c[1][i] }
        fseek(sound, at * 8, SEEK_SET); fwrite(x, 4, x.count, sound)
      }
    }
  }
  func finish() async { q.sync { drain(); fclose(sound); v.markAsFinished(); w.endSession(atSourceTime: CMClockGetTime(CMClockGetHostTimeClock())) }; await w.finishWriting() }
  func stream(_ s: SCStream, didStopWithError e: Error) { print("stopped: \(e)") }
}
let q = DispatchQueue(label: "rec"), rec = try Rec(CommandLine.arguments[1])
signal(SIGINT, SIG_IGN); let sig = DispatchSource.makeSignalSource(signal: SIGINT, queue: .main)
Task {
  do {
    let c = try await SCShareableContent.excludingDesktopWindows(false, onScreenWindowsOnly: false), d = c.displays.first { $0.displayID == CGMainDisplayID() }!
    let o = SCStreamConfiguration(); o.width = 2560; o.height = 1440; o.minimumFrameInterval = CMTime(value: 1, timescale: 30); o.showsCursor = false; o.capturesAudio = true; o.sampleRate = 48000; o.channelCount = 2; o.queueDepth = 8; o.pixelFormat = kCVPixelFormatType_420YpCbCr8BiPlanarVideoRange
    let s = SCStream(filter: SCContentFilter(display: d, excludingWindows: []), configuration: o, delegate: rec)
    try s.addStreamOutput(rec, type: .screen, sampleHandlerQueue: q); try s.addStreamOutput(rec, type: .audio, sampleHandlerQueue: q); try await s.startCapture(); print("recording"); fflush(stdout)
    sig.setEventHandler { Task { try? await s.stopCapture(); await rec.finish(); print("frames \(rec.n) lost \(rec.lost) held \(rec.held.count) \(String(describing: rec.w.error))"); exit(0) } }; sig.resume()
  } catch { print("error \(error)"); exit(1) }
}
RunLoop.main.run()

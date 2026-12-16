import AVFoundation
import SwiftRs
import Tauri
import UIKit
import WebKit

class MicrophonePlugin: Plugin {
  private var recorder: AVAudioRecorder?
  private var levels: Timer?
  private var paused = false

  public override func load(webview: WKWebView) {
    let center = NotificationCenter.default
    center.addObserver(
      self, selector: #selector(interrupted(_:)), name: AVAudioSession.interruptionNotification, object: nil)
    // An app without background audio can't record off screen, so the recording pauses there.
    center.addObserver(
      self, selector: #selector(leftScreen), name: UIApplication.didEnterBackgroundNotification, object: nil)
  }

  @objc func start(_ invoke: Invoke) {
    DispatchQueue.main.async {
      // Without the key, iOS ends the app the moment it asks for the microphone.
      guard Bundle.main.object(forInfoDictionaryKey: "NSMicrophoneUsageDescription") != nil else {
        return invoke.reject(
          "The microphone needs a reason to show your users. Add microphone = \"...\" under [permissions] in lairport.toml, then run `lairport sync` and rebuild the app.",
          code: "noReason")
      }
      guard self.recorder == nil else {
        return invoke.reject("A recording is already running. Stop it before you start another.", code: "busy")
      }
      let session = AVAudioSession.sharedInstance()
      switch session.recordPermission {
      case .granted:
        self.begin(invoke)
      case .denied:
        self.refused(invoke)
      default:
        session.requestRecordPermission { allowed in
          DispatchQueue.main.async { allowed ? self.begin(invoke) : self.refused(invoke) }
        }
      }
    }
  }

  @objc func pause(_ invoke: Invoke) {
    DispatchQueue.main.async {
      guard let recorder = self.recorder else { return self.notRecording(invoke) }
      recorder.pause()
      self.paused = true
      invoke.resolve()
    }
  }

  @objc func resume(_ invoke: Invoke) {
    DispatchQueue.main.async {
      guard let recorder = self.recorder else { return self.notRecording(invoke) }
      if self.paused {
        // After a phone call, the session is inactive until the app takes it back.
        guard (try? AVAudioSession.sharedInstance().setActive(true)) != nil, recorder.record() else {
          return invoke.reject(
            "The microphone is still in use, such as by a phone call. Try again once it ends.", code: "unavailable")
        }
        self.paused = false
      }
      invoke.resolve()
    }
  }

  @objc func stop(_ invoke: Invoke) {
    DispatchQueue.main.async {
      guard let recorder = self.recorder else { return self.notRecording(invoke) }
      // `currentTime` leaves out the paused time, and is 0 once stopped.
      let duration = recorder.currentTime
      recorder.stop()
      self.finish()
      let url = recorder.url
      let size = (try? FileManager.default.attributesOfItem(atPath: url.path)[.size] as? NSNumber)?.intValue ?? 0
      guard size > 0 else {
        try? FileManager.default.removeItem(at: url)
        return invoke.reject("The recording was too short to save.", code: "tooShort")
      }
      let stamp = DateFormatter()
      stamp.locale = Locale(identifier: "en_US_POSIX")
      stamp.dateFormat = "yyyyMMdd-HHmmss"
      invoke.resolve([
        "path": url.path,
        "name": "recording-\(stamp.string(from: Date())).m4a",
        "type": "audio/mp4",
        "duration": duration,
        "size": size,
      ])
    }
  }

  private func begin(_ invoke: Invoke) {
    guard recorder == nil else {
      return invoke.reject("A recording is already running. Stop it before you start another.", code: "busy")
    }
    do {
      let folder = FileManager.default.temporaryDirectory.appendingPathComponent("lairport-microphone")
      try FileManager.default.createDirectory(at: folder, withIntermediateDirectories: true)
      let url = folder.appendingPathComponent(UUID().uuidString.lowercased() + ".m4a")
      let session = AVAudioSession.sharedInstance()
      try session.setCategory(.playAndRecord, mode: .default, options: [.defaultToSpeaker, .allowBluetooth])
      try session.setActive(true)
      let recorder = try AVAudioRecorder(
        url: url,
        settings: [
          AVFormatIDKey: Int(kAudioFormatMPEG4AAC),
          AVSampleRateKey: 44100,
          AVNumberOfChannelsKey: 1,
          AVEncoderAudioQualityKey: AVAudioQuality.high.rawValue,
        ])
      recorder.isMeteringEnabled = true
      guard recorder.record() else {
        try? session.setActive(false, options: .notifyOthersOnDeactivation)
        return invoke.reject(
          "The microphone could not start, as another app or a phone call is using it.", code: "unavailable")
      }
      self.recorder = recorder
      paused = false
      levels = Timer.scheduledTimer(withTimeInterval: 0.1, repeats: true) { [weak self] _ in self?.reportLevel() }
      invoke.resolve()
    } catch {
      invoke.reject("The microphone could not start: \(error.localizedDescription)", code: "unavailable")
    }
  }

  private func reportLevel() {
    guard let recorder = recorder, !paused else { return }
    recorder.updateMeters()
    // Decibels below full scale, shown on the 60 dB a meter shows.
    let decibels = Double(recorder.averagePower(forChannel: 0))
    trigger("level", data: ["level": min(1, max(0, (decibels + 60) / 60))])
  }

  /// A phone call, Siri, or an alarm took the microphone. iOS pauses the recorder itself; the
  /// page hears of it, and `resume` carries on once the call ends.
  @objc private func interrupted(_ notification: Notification) {
    guard
      let raw = notification.userInfo?[AVAudioSessionInterruptionTypeKey] as? UInt,
      AVAudioSession.InterruptionType(rawValue: raw) == .began
    else { return }
    DispatchQueue.main.async { self.interrupt() }
  }

  @objc private func leftScreen() {
    DispatchQueue.main.async { self.interrupt() }
  }

  private func interrupt() {
    guard let recorder = recorder, !paused else { return }
    recorder.pause()
    paused = true
    trigger("interrupted", data: [:])
  }

  private func finish() {
    levels?.invalidate()
    levels = nil
    recorder = nil
    paused = false
    try? AVAudioSession.sharedInstance().setActive(false, options: .notifyOthersOnDeactivation)
  }

  private func refused(_ invoke: Invoke) {
    invoke.reject(
      "The microphone isn't allowed. Your user can allow it in the app's page in Settings, which native.device.openSettings() opens.",
      code: "permissionDenied")
  }

  private func notRecording(_ invoke: Invoke) {
    invoke.reject("There is no recording. Start one with native.microphone.start() first.", code: "notRecording")
  }
}

@_cdecl("init_plugin_microphone")
func initPlugin() -> Plugin {
  return MicrophonePlugin()
}

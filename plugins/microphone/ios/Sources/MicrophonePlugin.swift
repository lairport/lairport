import AVFoundation
import SwiftRs
import Tauri
import UIKit
import WebKit

struct FolderArgs: Decodable {
  /// Where the recordings are kept.
  let folder: String
}

/// The media plugin has these names too. The two share iOS's one audio session, but no code.
private extension Notification.Name {
  /// Asks who uses the audio. Each plugin answers in the dictionary that comes as the object.
  static let audioInUse = Notification.Name("app.lairport.audio.inUse")
  /// A recording is about to start.
  static let audioRecording = Notification.Name("app.lairport.audio.recording")
}

class MicrophonePlugin: Plugin {
  /// Finishes recordings one at a time, so `stop` and `recordings` never work on the same file.
  private let worker = DispatchQueue(label: "app.lairport.microphone")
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
    center.addObserver(self, selector: #selector(answerInUse(_:)), name: .audioInUse, object: nil)
  }

  @objc func start(_ invoke: Invoke) throws {
    let folder = URL(fileURLWithPath: try invoke.parseArgs(FolderArgs.self).folder, isDirectory: true)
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
        self.begin(invoke, in: folder)
      case .denied:
        self.refused(invoke)
      default:
        session.requestRecordPermission { allowed in
          DispatchQueue.main.async { allowed ? self.begin(invoke, in: folder) : self.refused(invoke) }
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
      recorder.stop()
      self.finish()
      let raw = recorder.url
      self.worker.async {
        do {
          if try Recordings.hasSound(raw) {
            invoke.resolve(try Recordings.details(try Recordings.finish(raw)))
          } else {
            try? FileManager.default.removeItem(at: raw)
            invoke.reject("The recording was too short to save.", code: "tooShort")
          }
        } catch {
          invoke.reject(
            "The recording could not be saved as an .m4a file: \(error.localizedDescription). The sound is still on the phone, and native.microphone.recordings() tries again.",
            code: "notSaved")
        }
      }
    }
  }

  /// The finished recordings, with those that a closed app left unfinished. One that can't be
  /// finished stays, for the next call.
  @objc func recordings(_ invoke: Invoke) throws {
    let folder = URL(fileURLWithPath: try invoke.parseArgs(FolderArgs.self).folder, isDirectory: true)
    worker.async {
      let unfinished = Recordings.unfinished(in: folder)
      // Read after the folder was listed, so a recording that starts meanwhile is safe.
      let running = DispatchQueue.main.sync { self.recorder?.url.lastPathComponent }
      for raw in unfinished where raw.lastPathComponent != running {
        self.kept(raw) {
          if try Recordings.hasSound(raw) {
            _ = try Recordings.finish(raw)
          } else {
            try FileManager.default.removeItem(at: raw)
          }
        }
      }
      var recordings: [JsonObject] = []
      for finished in Recordings.finished(in: folder) {
        self.kept(finished) { recordings.append(try Recordings.details(finished)) }
      }
      invoke.resolve(["recordings": recordings])
    }
  }

  /// Runs `work` on a file, so that one bad file doesn't hide the other recordings.
  private func kept(_ file: URL, _ work: () throws -> Void) {
    do {
      try work()
    } catch {
      Logger.error("The recording \(file.lastPathComponent) could not be read: \(error)")
    }
  }

  private func begin(_ invoke: Invoke, in folder: URL) {
    guard recorder == nil else {
      return invoke.reject("A recording is already running. Stop it before you start another.", code: "busy")
    }
    do {
      try Recordings.leaveOutOfBackups(folder)
      let session = AVAudioSession.sharedInstance()
      try session.setCategory(.playAndRecord, mode: .default, options: [.defaultToSpeaker, .allowBluetooth])
      try session.setActive(true)
      let recorder = try AVAudioRecorder(
        url: Recordings.next(in: folder),
        settings: [
          AVFormatIDKey: Int(kAudioFormatMPEG4AAC),
          AVSampleRateKey: 44100,
          AVNumberOfChannelsKey: 1,
          AVEncoderAudioQualityKey: AVAudioQuality.high.rawValue,
        ])
      recorder.isMeteringEnabled = true
      // The media plugin pauses before this returns, so the recording doesn't hear it.
      NotificationCenter.default.post(name: .audioRecording, object: nil)
      guard recorder.record() else {
        giveBackAudio()
        return invoke.reject(
          "The microphone could not start, as another app or a phone call is using it.", code: "unavailable")
      }
      self.recorder = recorder
      paused = false
      levels = Timer.scheduledTimer(withTimeInterval: 0.1, repeats: true) { [weak self] _ in self?.reportLevel() }
      invoke.resolve()
    } catch {
      giveBackAudio()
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
    giveBackAudio()
  }

  /// Tells other apps that they can carry on. Audio of the media plugin that never paused, as the
  /// recording failed to start, keeps the session instead. Call it on the main thread, where the
  /// answer is read.
  private func giveBackAudio() {
    let session = AVAudioSession.sharedInstance()
    let answers = NSMutableDictionary()
    NotificationCenter.default.post(name: .audioInUse, object: answers)
    if answers["playing"] != nil {
      try? session.setCategory(.playback, mode: .default)
    } else {
      try? session.setActive(false, options: .notifyOthersOnDeactivation)
    }
  }

  /// A paused recording counts too, as `resume` needs the session.
  @objc private func answerInUse(_ notification: Notification) {
    guard recorder != nil, let answers = notification.object as? NSMutableDictionary else { return }
    answers["recording"] = true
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

@_cdecl("init_plugin_lairport_microphone")
func initPlugin() -> Plugin {
  return MicrophonePlugin()
}

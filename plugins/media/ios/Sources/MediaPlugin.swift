import AVFoundation
import MediaPlayer
import SwiftRs
import Tauri
import UIKit
import WebKit

struct PlayArgs: Decodable {
  let url: String
  let title: String
  let artist: String?
  let album: String?
  let artwork: String?
}

struct SeekArgs: Decodable {
  let seconds: Double
}

/// How far the lock screen's skip buttons move, as on Android.
private let skipSeconds = 15.0

/// The microphone plugin has these names too. The two share iOS's one audio session, but no code.
private extension Notification.Name {
  /// Asks who uses the audio. Each plugin answers in the dictionary that comes as the object.
  static let audioInUse = Notification.Name("app.lairport.audio.inUse")
  /// A recording is about to start.
  static let audioRecording = Notification.Name("app.lairport.audio.recording")
}

class MediaPlugin: Plugin {
  private let player = AVPlayer()
  /// The address of what is playing or paused, as the page gave it.
  private var url: String?
  /// What the lock screen and Control Center show.
  private var info: [String: Any] = [:]
  private var ticks: Any?
  private var ended: NSObjectProtocol?
  private var itemStatus: NSKeyValueObservation?
  private var playerStatus: NSKeyValueObservation?
  private var commandsReady = false
  private var playing = false
  /// Whether a phone call or Siri paused the player, so it carries on once they end.
  private var interruptedWhilePlaying = false

  public override func load(webview: WKWebView) {
    let center = NotificationCenter.default
    center.addObserver(
      self, selector: #selector(interrupted(_:)), name: AVAudioSession.interruptionNotification, object: nil)
    center.addObserver(
      self, selector: #selector(routeChanged(_:)), name: AVAudioSession.routeChangeNotification, object: nil)
    center.addObserver(self, selector: #selector(answerInUse(_:)), name: .audioInUse, object: nil)
    center.addObserver(self, selector: #selector(recordingStarts), name: .audioRecording, object: nil)
    playerStatus = player.observe(\.timeControlStatus, options: [.new]) { [weak self] _, _ in
      DispatchQueue.main.async { self?.statusChanged() }
    }
    ticks = player.addPeriodicTimeObserver(
      forInterval: CMTime(seconds: 1, preferredTimescale: 600), queue: .main
    ) { [weak self] _ in
      guard let self = self, self.player.timeControlStatus == .playing else { return }
      self.report("position")
    }
  }

  @objc func play(_ invoke: Invoke) throws {
    let args = try invoke.parseArgs(PlayArgs.self)
    DispatchQueue.main.async {
      guard let address = URL(string: args.url) else {
        return invoke.reject("\"\(args.url)\" can't be played.", code: "notAllowed")
      }
      guard !self.isRecording() else { return self.refusedByRecording(invoke) }
      do {
        try self.takeAudio()
      } catch {
        return invoke.reject(
          "The audio could not start, as a phone call or another app is using it.", code: "unavailable")
      }
      self.prepareCommands()
      self.forgetItem()

      let item = AVPlayerItem(url: address)
      self.url = args.url
      self.itemStatus = item.observe(\.status, options: [.new]) { [weak self] item, _ in
        DispatchQueue.main.async {
          guard let self = self, item === self.player.currentItem else { return }
          if item.status == .failed {
            self.report("error", message: self.failure(of: item))
          } else if item.status == .readyToPlay {
            self.updateNowPlaying()
          }
        }
      }
      self.ended = NotificationCenter.default.addObserver(
        forName: .AVPlayerItemDidPlayToEndTime, object: item, queue: .main
      ) { [weak self] _ in
        self?.playing = false
        self?.updateNowPlaying()
        self?.report("ended")
      }

      var info: [String: Any] = [MPMediaItemPropertyTitle: args.title]
      info[MPMediaItemPropertyArtist] = args.artist
      info[MPMediaItemPropertyAlbumTitle] = args.album
      self.info = info
      self.player.replaceCurrentItem(with: item)
      self.player.play()
      self.updateNowPlaying()
      if let artwork = args.artwork.flatMap({ URL(string: $0) }) {
        self.loadArtwork(artwork, for: args.url)
      }
      invoke.resolve()
    }
  }

  @objc func pause(_ invoke: Invoke) {
    DispatchQueue.main.async {
      guard self.player.currentItem != nil else { return self.notPlaying(invoke) }
      self.player.pause()
      self.updateNowPlaying()
      invoke.resolve()
    }
  }

  @objc func resume(_ invoke: Invoke) {
    DispatchQueue.main.async {
      guard self.player.currentItem != nil else { return self.notPlaying(invoke) }
      guard !self.isRecording() else { return self.refusedByRecording(invoke) }
      guard self.carryOn() else {
        return invoke.reject(
          "The audio can't play while a phone call or another app is using it. Try again once it ends.",
          code: "unavailable")
      }
      invoke.resolve()
    }
  }

  @objc func stop(_ invoke: Invoke) {
    DispatchQueue.main.async {
      let had = self.player.currentItem != nil
      self.forgetItem()
      self.player.replaceCurrentItem(with: nil)
      self.url = nil
      self.info = [:]
      self.playing = false
      MPNowPlayingInfoCenter.default().nowPlayingInfo = nil
      if !self.isRecording() {
        try? AVAudioSession.sharedInstance().setActive(false, options: .notifyOthersOnDeactivation)
      }
      if had { self.report("stopped") }
      invoke.resolve()
    }
  }

  @objc func seek(_ invoke: Invoke) throws {
    let args = try invoke.parseArgs(SeekArgs.self)
    DispatchQueue.main.async {
      guard self.player.currentItem != nil else { return self.notPlaying(invoke) }
      self.moveTo(max(0, args.seconds))
      invoke.resolve()
    }
  }

  @objc func state(_ invoke: Invoke) {
    DispatchQueue.main.async {
      invoke.resolve(self.snapshot().mapValues { $0 as Any? })
    }
  }

  /// Makes the audio session the player's. A recording leaves it inactive and with its own category.
  private func takeAudio() throws {
    let session = AVAudioSession.sharedInstance()
    try session.setCategory(.playback, mode: .default)
    try session.setActive(true)
  }

  /// Plays again after a pause, from the start once it ended. False during a recording, and while
  /// a call holds the audio.
  private func carryOn() -> Bool {
    guard !isRecording(), (try? takeAudio()) != nil else { return false }
    if atEnd() { player.seek(to: .zero) }
    player.play()
    updateNowPlaying()
    return true
  }

  private func moveTo(_ seconds: Double) {
    player.seek(to: CMTime(seconds: seconds, preferredTimescale: 600)) { [weak self] _ in
      DispatchQueue.main.async {
        self?.updateNowPlaying()
        self?.report("position")
      }
    }
  }

  private func statusChanged() {
    let now = player.timeControlStatus == .playing
    // Waiting for the network to buffer is neither playing nor paused yet.
    guard player.timeControlStatus != .waitingToPlayAtSpecifiedRate, now != playing else { return }
    playing = now
    updateNowPlaying()
    if now {
      report("playing")
    } else if player.currentItem != nil && !atEnd() {
      report("paused")
    }
  }

  /// The lock screen, Control Center, and headphones' buttons, set up on the first `play`.
  private func prepareCommands() {
    guard !commandsReady else { return }
    commandsReady = true
    let commands = MPRemoteCommandCenter.shared()
    commands.playCommand.addTarget { [weak self] _ in
      guard let self = self, self.player.currentItem != nil, self.carryOn() else { return .noActionableNowPlayingItem }
      return .success
    }
    commands.pauseCommand.addTarget { [weak self] _ in
      guard let self = self, self.player.currentItem != nil else { return .noActionableNowPlayingItem }
      self.player.pause()
      return .success
    }
    commands.togglePlayPauseCommand.addTarget { [weak self] _ in
      guard let self = self, self.player.currentItem != nil else { return .noActionableNowPlayingItem }
      if self.player.timeControlStatus == .paused {
        return self.carryOn() ? .success : .commandFailed
      }
      self.player.pause()
      return .success
    }
    commands.skipForwardCommand.preferredIntervals = [NSNumber(value: skipSeconds)]
    commands.skipForwardCommand.addTarget { [weak self] _ in
      guard let self = self, self.player.currentItem != nil else { return .noActionableNowPlayingItem }
      let end = self.duration() ?? .greatestFiniteMagnitude
      self.moveTo(min(end, self.position() + skipSeconds))
      return .success
    }
    commands.skipBackwardCommand.preferredIntervals = [NSNumber(value: skipSeconds)]
    commands.skipBackwardCommand.addTarget { [weak self] _ in
      guard let self = self, self.player.currentItem != nil else { return .noActionableNowPlayingItem }
      self.moveTo(max(0, self.position() - skipSeconds))
      return .success
    }
    commands.changePlaybackPositionCommand.addTarget { [weak self] event in
      guard let self = self, self.player.currentItem != nil,
        let event = event as? MPChangePlaybackPositionCommandEvent
      else { return .noActionableNowPlayingItem }
      self.moveTo(event.positionTime)
      return .success
    }
  }

  /// A phone call, Siri, or an alarm took the audio. iOS pauses the player itself, and the
  /// player carries on afterwards when iOS says it should.
  @objc private func interrupted(_ notification: Notification) {
    guard
      let info = notification.userInfo,
      let raw = info[AVAudioSessionInterruptionTypeKey] as? UInt,
      let type = AVAudioSession.InterruptionType(rawValue: raw)
    else { return }
    let options = AVAudioSession.InterruptionOptions(
      rawValue: info[AVAudioSessionInterruptionOptionKey] as? UInt ?? 0)
    DispatchQueue.main.async {
      switch type {
      case .began:
        guard self.playing else { return }
        self.interruptedWhilePlaying = true
        self.report("interrupted")
      case .ended:
        if self.interruptedWhilePlaying && options.contains(.shouldResume) {
          _ = self.carryOn()
        }
        self.interruptedWhilePlaying = false
      @unknown default:
        break
      }
    }
  }

  /// Headphones were unplugged or Bluetooth disconnected: pause, rather than play out loud.
  @objc private func routeChanged(_ notification: Notification) {
    guard
      let raw = notification.userInfo?[AVAudioSessionRouteChangeReasonKey] as? UInt,
      AVAudioSession.RouteChangeReason(rawValue: raw) == .oldDeviceUnavailable
    else { return }
    DispatchQueue.main.async {
      guard self.playing else { return }
      self.player.pause()
      self.report("interrupted")
    }
  }

  /// Whether the microphone plugin has a recording, running or paused. It answers before `post`
  /// returns. Call it on the main thread, where the answer is read.
  private func isRecording() -> Bool {
    let answers = NSMutableDictionary()
    NotificationCenter.default.post(name: .audioInUse, object: answers)
    return answers["recording"] != nil
  }

  /// Audio that still loads counts too, and audio that carries on after a phone call. Audio that is
  /// paused or ended doesn't, so other apps can have the session, and `resume` takes it back.
  @objc private func answerInUse(_ notification: Notification) {
    guard player.currentItem != nil, player.timeControlStatus != .paused || interruptedWhilePlaying,
      let answers = notification.object as? NSMutableDictionary
    else { return }
    answers["playing"] = true
  }

  /// Unlike after a phone call, the player stays paused once the recording ends.
  @objc private func recordingStarts() {
    interruptedWhilePlaying = false
    // Audio that still loads would start in the middle of the recording, so it pauses too.
    guard player.currentItem != nil, player.timeControlStatus != .paused else { return }
    player.pause()
    updateNowPlaying()
    report("interrupted")
  }

  private func loadArtwork(_ artwork: URL, for address: String) {
    URLSession.shared.dataTask(with: artwork) { [weak self] data, _, _ in
      guard let data = data, let image = UIImage(data: data) else { return }
      DispatchQueue.main.async {
        guard let self = self, self.url == address else { return }
        self.info[MPMediaItemPropertyArtwork] = MPMediaItemArtwork(boundsSize: image.size) { _ in image }
        self.updateNowPlaying()
      }
    }.resume()
  }

  private func updateNowPlaying() {
    guard url != nil else { return }
    info[MPNowPlayingInfoPropertyElapsedPlaybackTime] = position()
    info[MPNowPlayingInfoPropertyPlaybackRate] = player.timeControlStatus == .paused ? 0.0 : 1.0
    info[MPMediaItemPropertyPlaybackDuration] = duration()
    MPNowPlayingInfoCenter.default().nowPlayingInfo = info
  }

  private func forgetItem() {
    if let ended = ended { NotificationCenter.default.removeObserver(ended) }
    ended = nil
    itemStatus = nil
    interruptedWhilePlaying = false
  }

  private func position() -> Double {
    let seconds = player.currentTime().seconds
    return seconds.isFinite ? seconds : 0
  }

  /// Seconds long, or nil until it is known and for a live stream.
  private func duration() -> Double? {
    guard let seconds = player.currentItem?.duration.seconds, seconds.isFinite else { return nil }
    return seconds
  }

  private func atEnd() -> Bool {
    guard let duration = duration() else { return false }
    return position() >= duration - 0.25
  }

  private func snapshot() -> JSObject {
    let hasItem = player.currentItem != nil
    return [
      "playing": player.timeControlStatus == .playing,
      "position": hasItem ? position() : 0,
      "duration": duration().map { $0 as JSValue } ?? NSNull(),
      "url": url.map { $0 as JSValue } ?? NSNull(),
    ]
  }

  private func report(_ event: String, message: String? = nil) {
    var change = snapshot()
    change["event"] = event
    if let message = message { change["message"] = message }
    trigger("change", data: change)
  }

  private func failure(of item: AVPlayerItem) -> String {
    if let status = refusedStatus(of: item) {
      return "The server refused the audio with \(status). The player sends no session cookie, so play a signed URL."
    }
    return "The audio could not play: \(item.error?.localizedDescription ?? "unknown error")"
  }

  /// 401 or 403 when the server refused the audio, or nil when something else went wrong.
  private func refusedStatus(of item: AVPlayerItem) -> Int? {
    if let asset = item.asset as? AVURLAsset, asset.url.isFileURL { return nil }
    if let status = item.errorLog()?.events.last?.errorStatusCode, status == 401 || status == 403 {
      return status
    }
    // The log is for streams. A plain file fails with the URL error that stands for the status.
    var error = item.error as NSError?
    while let current = error {
      if current.domain == NSURLErrorDomain {
        if current.code == NSURLErrorUserAuthenticationRequired { return 401 }
        if current.code == NSURLErrorNoPermissionsToReadFile { return 403 }
      }
      error = current.userInfo[NSUnderlyingErrorKey] as? NSError
    }
    return nil
  }

  private func refusedByRecording(_ invoke: Invoke) {
    invoke.reject(
      "The audio can't play during a recording. Stop the recording with native.microphone.stop() first.",
      code: "unavailable")
  }

  private func notPlaying(_ invoke: Invoke) {
    invoke.reject("Nothing is playing. Start something with native.media.play() first.", code: "notPlaying")
  }
}

@_cdecl("init_plugin_lairport_media")
func initPlugin() -> Plugin {
  return MediaPlugin()
}

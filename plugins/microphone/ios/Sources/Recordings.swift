import AVFoundation
import Tauri

/// The files of the recordings, each named by the time it started: an `.aac` file while it
/// records, which stays readable when the app is closed, and an `.m4a` file once it is finished.
enum Recordings {
  /// AVAudioRecorder picks the format of the file by its extension: `.aac` is ADTS, in which each
  /// frame of sound stands alone. A CAF file has the frames' sizes in a table of its own.
  static func next(in folder: URL) -> URL {
    let started = Int(Date().timeIntervalSince1970 * 1000)
    return folder.appendingPathComponent("\(started)-\(UUID().uuidString.lowercased()).aac")
  }

  static func unfinished(in folder: URL) -> [URL] { files(in: folder, "aac") }

  static func finished(in folder: URL) -> [URL] { files(in: folder, "m4a") }

  private static func files(in folder: URL, _ type: String) -> [URL] {
    let files = try? FileManager.default.contentsOfDirectory(at: folder, includingPropertiesForKeys: nil)
    return (files ?? []).filter { $0.pathExtension == type }
  }

  static func leaveOutOfBackups(_ folder: URL) throws {
    var folder = folder
    var values = URLResourceValues()
    values.isExcludedFromBackup = true
    try folder.setResourceValues(values)
  }

  /// Whether the file has one whole frame of sound. A frame's header has its length in 13 bits.
  /// A file that `recordings` finished while `stop` waited is gone, and has sound.
  static func hasSound(_ raw: URL) throws -> Bool {
    guard FileManager.default.fileExists(atPath: raw.path) else { return true }
    let file = try FileHandle(forReadingFrom: raw)
    defer { file.closeFile() }
    let header = [UInt8](file.readData(ofLength: 7))
    guard header.count == 7 else { return false }
    let length = Int(header[3] & 0x03) << 11 | Int(header[4]) << 3 | Int(header[5]) >> 5
    return try size(raw) >= length
  }

  /// Copies the sound into an `.m4a` file without encoding it again, then deletes the `.aac` file.
  /// Waits for the copy, so call it off the main thread.
  static func finish(_ raw: URL) throws -> URL {
    let finished = raw.deletingPathExtension().appendingPathExtension("m4a")
    let files = FileManager.default
    guard files.fileExists(atPath: raw.path) else { return finished }
    let copy = files.temporaryDirectory.appendingPathComponent(UUID().uuidString + ".m4a")
    defer { try? files.removeItem(at: copy) }

    // An .aac file has no index, so without this its length is a guess.
    let sound = AVURLAsset(url: raw, options: [AVURLAssetPreferPreciseDurationAndTimingKey: true])
    guard let export = AVAssetExportSession(asset: sound, presetName: AVAssetExportPresetPassthrough) else {
      throw CocoaError(.fileReadCorruptFile)
    }
    export.outputURL = copy
    export.outputFileType = .m4a
    let done = DispatchSemaphore(value: 0)
    export.exportAsynchronously { done.signal() }
    done.wait()
    guard export.status == .completed else { throw export.error ?? CocoaError(.fileWriteUnknown) }

    // One is there when the app was closed before it deleted the .aac file.
    if files.fileExists(atPath: finished.path) { try files.removeItem(at: finished) }
    try files.moveItem(at: copy, to: finished)
    try? files.removeItem(at: raw)
    return finished
  }

  /// What the page gets for a finished recording. Its name has the time it started.
  static func details(_ finished: URL) throws -> JsonObject {
    // Seconds of sound. A pause adds none, as nothing is written then.
    let duration = AVURLAsset(url: finished).duration
    guard let started = finished.lastPathComponent.split(separator: "-").first.flatMap({ Double($0) }),
      duration.isNumeric
    else { throw CocoaError(.fileReadCorruptFile) }
    let stamp = DateFormatter()
    stamp.locale = Locale(identifier: "en_US_POSIX")
    stamp.dateFormat = "yyyyMMdd-HHmmss"
    return [
      "path": finished.path,
      "name": "recording-\(stamp.string(from: Date(timeIntervalSince1970: started / 1000))).m4a",
      "type": "audio/mp4",
      "duration": duration.seconds,
      "size": try size(finished),
    ]
  }

  private static func size(_ file: URL) throws -> Int {
    (try FileManager.default.attributesOfItem(atPath: file.path)[.size] as? NSNumber)?.intValue ?? 0
  }
}

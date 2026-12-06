import Foundation
import ImageIO
import UniformTypeIdentifiers

/// Saves photos and videos into the plugin's cache folder, where `read` hands them to the page.
/// Kept apart from the plugin, with no UIKit, so its tests run with `swift test` on a Mac.
public struct Media {
  public struct Saved: Equatable {
    public let path: String
    public let name: String
    public let mimeType: String

    public init(path: String, name: String, mimeType: String) {
      self.path = path
      self.name = name
      self.mimeType = mimeType
    }
  }

  public let folder: URL

  public init(folder: URL) {
    self.folder = folder
  }

  /// The plugin's folder in the app's caches.
  public static var cache: Media {
    let caches = FileManager.default.urls(for: .cachesDirectory, in: .userDomainMask)[0]
    return Media(folder: caches.appendingPathComponent("lairport-camera", isDirectory: true))
  }

  /// Deletes files the page never read, from an earlier launch.
  public func clear() {
    try? FileManager.default.removeItem(at: folder)
  }

  /// Writes JPEG `data`, such as a photo the camera took, shrunk to `maxSize` when given.
  public func savePhoto(_ data: Data, name: String, maxSize: Int?, quality: Double) throws -> Saved {
    let file = try newFile("jpg")
    try encodeJPEG(data, maxSize: maxSize, quality: quality).write(to: file)
    return Saved(path: file.path, name: name, mimeType: "image/jpeg")
  }

  /// Moves a picked or recorded file at `source` into the folder. A photo becomes a JPEG when
  /// `maxSize` is given, or when it is HEIC, which browsers and most servers can't show.
  public func save(_ source: URL, name: String, maxSize: Int?, quality: Double) throws -> Saved {
    let type = UTType(filenameExtension: source.pathExtension)
    let isPhoto = type?.conforms(to: .image) == true && type?.conforms(to: .gif) != true
    let base = (name as NSString).deletingPathExtension

    if isPhoto && (maxSize != nil || type?.conforms(to: .heic) == true || type?.conforms(to: .heif) == true) {
      return try savePhoto(Data(contentsOf: source), name: base + ".jpg", maxSize: maxSize, quality: quality)
    }

    let file = try newFile(source.pathExtension.isEmpty ? "bin" : source.pathExtension.lowercased())
    try FileManager.default.copyItem(at: source, to: file)
    return Saved(path: file.path, name: name, mimeType: type?.preferredMIMEType ?? "application/octet-stream")
  }

  /// Moves a file into the folder as it is, such as a video the camera recorded.
  public func move(_ source: URL, name: String) throws -> Saved {
    let type = UTType(filenameExtension: source.pathExtension)
    let file = try newFile(source.pathExtension.isEmpty ? "bin" : source.pathExtension.lowercased())
    try FileManager.default.moveItem(at: source, to: file)
    return Saved(path: file.path, name: name, mimeType: type?.preferredMIMEType ?? "application/octet-stream")
  }

  /// `data` as an upright JPEG no wider or taller than `maxSize`. ImageIO turns it as its
  /// orientation says, and the JPEG keeps no metadata, so no location either.
  public func encodeJPEG(_ data: Data, maxSize: Int?, quality: Double) throws -> Data {
    guard let source = CGImageSourceCreateWithData(data as CFData, nil),
      let properties = CGImageSourceCopyPropertiesAtIndex(source, 0, nil) as? [CFString: Any],
      let width = properties[kCGImagePropertyPixelWidth] as? Int,
      let height = properties[kCGImagePropertyPixelHeight] as? Int
    else {
      throw MediaError.undecodable
    }

    let options: [CFString: Any] = [
      kCGImageSourceCreateThumbnailFromImageAlways: true,
      kCGImageSourceCreateThumbnailWithTransform: true,
      kCGImageSourceThumbnailMaxPixelSize: min(maxSize ?? Int.max, max(width, height)),
    ]
    guard let image = CGImageSourceCreateThumbnailAtIndex(source, 0, options as CFDictionary) else {
      throw MediaError.undecodable
    }

    let output = NSMutableData()
    guard
      let destination = CGImageDestinationCreateWithData(output, UTType.jpeg.identifier as CFString, 1, nil)
    else {
      throw MediaError.undecodable
    }
    let compression = [kCGImageDestinationLossyCompressionQuality: min(max(quality, 0), 1)] as CFDictionary
    CGImageDestinationAddImage(destination, image, compression)
    guard CGImageDestinationFinalize(destination) else {
      throw MediaError.undecodable
    }
    return output as Data
  }

  private func newFile(_ ext: String) throws -> URL {
    try FileManager.default.createDirectory(at: folder, withIntermediateDirectories: true)
    return folder.appendingPathComponent(UUID().uuidString).appendingPathExtension(ext)
  }
}

public enum MediaError: Error, CustomStringConvertible {
  case undecodable

  public var description: String {
    "the photo could not be decoded"
  }
}

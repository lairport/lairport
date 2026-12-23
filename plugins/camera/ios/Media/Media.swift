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

  /// Writes a photo the camera took, which is a JPEG already.
  public func savePhoto(_ jpeg: Data, name: String) throws -> Saved {
    let file = try write("jpg") { try jpeg.write(to: $0) }
    return Saved(path: file.path, name: name, mimeType: "image/jpeg")
  }

  /// Copies a picked file at `source` into the folder. A photo becomes a JPEG when `maxSize` is
  /// given, when it is HEIC, which browsers and most servers can't show, or when its location can't
  /// be removed any other way. Anything else, such as a video, stays as it is.
  public func save(_ source: URL, name: String, maxSize: Int?, quality: Double?, keepLocation: Bool) throws -> Saved {
    // A decoded photo takes far more memory than its file, so it goes before the next one loads.
    try autoreleasepool { () -> Saved in
      let type = UTType(filenameExtension: source.pathExtension)
      let mimeType = type?.preferredMIMEType ?? "application/octet-stream"

      if type?.conforms(to: .image) == true && type?.conforms(to: .gif) != true {
        let photo = CGImageSourceCreateWithURL(source as CFURL, [kCGImageSourceShouldCache: false] as CFDictionary)
        let isHEIC = type?.conforms(to: .heic) == true || type?.conforms(to: .heif) == true
        let isMotion = !keepLocation && isMotionPhoto(source)
        let remove = isMotion || (!keepLocation && photo.map(hasLocation) == true)

        if maxSize == nil && !isHEIC && remove && !isMotion, let photo = photo,
          let file = try? write(extensionOf(source), { try copyWithoutLocation(photo, to: $0) })
        {
          return Saved(path: file.path, name: name, mimeType: mimeType)
        }
        if maxSize != nil || isHEIC || remove {
          guard let photo = photo else { throw MediaError.undecodable }
          let jpeg = try encodeJPEG(photo, maxSize: maxSize, quality: quality ?? (maxSize == nil ? 1 : 0.8))
          return try savePhoto(jpeg, name: (name as NSString).deletingPathExtension + ".jpg")
        }
      }

      let file = try write(extensionOf(source)) { try FileManager.default.copyItem(at: source, to: $0) }
      return Saved(path: file.path, name: name, mimeType: mimeType)
    }
  }

  /// Moves a file into the folder as it is, such as a video the camera recorded.
  public func move(_ source: URL, name: String) throws -> Saved {
    let type = UTType(filenameExtension: source.pathExtension)
    let file = try write(extensionOf(source)) { try FileManager.default.moveItem(at: source, to: $0) }
    return Saved(path: file.path, name: name, mimeType: type?.preferredMIMEType ?? "application/octet-stream")
  }

  /// `photo` as an upright JPEG no wider or taller than `maxSize`. ImageIO turns it as its
  /// orientation says, and the JPEG keeps no metadata, so no location either.
  public func encodeJPEG(_ photo: CGImageSource, maxSize: Int?, quality: Double) throws -> Data {
    guard let properties = CGImageSourceCopyPropertiesAtIndex(photo, 0, nil) as? [CFString: Any],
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
    guard let image = CGImageSourceCreateThumbnailAtIndex(photo, 0, options as CFDictionary) else {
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

  /// Whether the photo says where it was taken, in its EXIF or its XMP.
  func hasLocation(_ photo: CGImageSource) -> Bool {
    let properties = CGImageSourceCopyPropertiesAtIndex(photo, 0, nil) as? [CFString: Any]
    if properties?[kCGImagePropertyGPSDictionary] != nil { return true }
    guard let metadata = CGImageSourceCopyMetadataAtIndex(photo, 0, nil) else { return false }
    return CGImageMetadataCopyTagWithPath(metadata, nil, "exif:GPSLatitude" as CFString) != nil
  }

  /// Whether the file says it is a motion photo, which has a video behind the picture. The video
  /// can hold a location of its own.
  func isMotionPhoto(_ file: URL) -> Bool {
    guard let bytes = try? Data(contentsOf: file, options: .mappedIfSafe) else { return false }
    return ["MotionPhoto", "MicroVideo"].contains { bytes.range(of: Data($0.utf8)) != nil }
  }

  /// Copies the photo without encoding it again. The rest of its metadata stays, such as the
  /// orientation. Throws for a type ImageIO can't write, such as WebP.
  private func copyWithoutLocation(_ photo: CGImageSource, to file: URL) throws {
    guard let type = CGImageSourceGetType(photo),
      let destination = CGImageDestinationCreateWithURL(file as CFURL, type, 1, nil)
    else {
      throw MediaError.located
    }
    let options = [kCGImageMetadataShouldExcludeGPS: true] as CFDictionary
    guard CGImageDestinationCopyImageSource(destination, photo, options, nil),
      let copy = CGImageSourceCreateWithURL(file as CFURL, nil), !hasLocation(copy)
    else {
      throw MediaError.located
    }
  }

  private func extensionOf(_ source: URL) -> String {
    source.pathExtension.isEmpty ? "bin" : source.pathExtension.lowercased()
  }

  /// Has `save` write a new file in the folder, and deletes it when that fails.
  private func write(_ ext: String, _ save: (URL) throws -> Void) throws -> URL {
    let file = try newFile(ext)
    do {
      try save(file)
    } catch {
      try? FileManager.default.removeItem(at: file)
      throw error
    }
    return file
  }

  private func newFile(_ ext: String) throws -> URL {
    try FileManager.default.createDirectory(at: folder, withIntermediateDirectories: true)
    return folder.appendingPathComponent(UUID().uuidString).appendingPathExtension(ext)
  }
}

public enum MediaError: LocalizedError {
  case undecodable
  case located
  case unsupported

  public var errorDescription: String? {
    switch self {
    case .undecodable: return "the photo could not be decoded"
    case .located: return "its location could not be removed"
    case .unsupported: return "it is neither a photo nor a video"
    }
  }
}

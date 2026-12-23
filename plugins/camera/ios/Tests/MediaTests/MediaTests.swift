import CoreGraphics
import Foundation
import ImageIO
import UniformTypeIdentifiers
import XCTest

@testable import Media

final class MediaTests: XCTestCase {
  var media: Media!

  override func setUp() {
    media = Media(folder: FileManager.default.temporaryDirectory.appendingPathComponent(UUID().uuidString))
  }

  override func tearDown() {
    media.clear()
  }

  /// A 400 × 200 JPEG whose EXIF says to turn it a quarter right, as a phone held upright writes.
  func sidewaysPhoto() -> Data {
    let context = CGContext(
      data: nil, width: 400, height: 200, bitsPerComponent: 8, bytesPerRow: 0,
      space: CGColorSpaceCreateDeviceRGB(), bitmapInfo: CGImageAlphaInfo.noneSkipLast.rawValue)!
    context.setFillColor(red: 1, green: 0, blue: 0, alpha: 1)
    context.fill(CGRect(x: 0, y: 0, width: 400, height: 200))
    let output = NSMutableData()
    let destination = CGImageDestinationCreateWithData(output, UTType.jpeg.identifier as CFString, 1, nil)!
    let properties = [
      kCGImagePropertyOrientation: 6,
      kCGImagePropertyGPSDictionary: [kCGImagePropertyGPSLatitude: 43.65],
    ] as CFDictionary
    CGImageDestinationAddImage(destination, context.makeImage()!, properties)
    CGImageDestinationFinalize(destination)
    return output as Data
  }

  func source(_ data: Data) -> CGImageSource {
    CGImageSourceCreateWithData(data as CFData, nil)!
  }

  /// Writes `data` as a file the picker could give, deleted when the test ends.
  func picked(_ data: Data, as ext: String) throws -> URL {
    let file = FileManager.default.temporaryDirectory.appendingPathComponent(UUID().uuidString + "." + ext)
    try data.write(to: file)
    addTeardownBlock { try? FileManager.default.removeItem(at: file) }
    return file
  }

  func properties(of data: Data) -> [CFString: Any] {
    CGImageSourceCopyPropertiesAtIndex(source(data), 0, nil) as! [CFString: Any]
  }

  func size(of data: Data) -> (Int, Int) {
    let properties = self.properties(of: data)
    return (properties[kCGImagePropertyPixelWidth] as! Int, properties[kCGImagePropertyPixelHeight] as! Int)
  }

  func testShrinksAndTurnsAPhotoUpright() throws {
    let jpeg = try media.encodeJPEG(source(sidewaysPhoto()), maxSize: 100, quality: 0.8)
    let (width, height) = size(of: jpeg)

    XCTAssertEqual(width, 50)
    XCTAssertEqual(height, 100)
  }

  func testKeepsTheSizeWithoutAMaximum() throws {
    let (width, height) = size(of: try media.encodeJPEG(source(sidewaysPhoto()), maxSize: nil, quality: 0.8))

    XCTAssertEqual(width, 200)
    XCTAssertEqual(height, 400)
  }

  func testDropsTheLocation() throws {
    let jpeg = try media.encodeJPEG(source(sidewaysPhoto()), maxSize: 100, quality: 0.8)

    XCTAssertNil(properties(of: jpeg)[kCGImagePropertyGPSDictionary])
  }

  func testEncodesAFileOnceAtFullQualityWithoutAMaximum() throws {
    let file = try picked(sidewaysPhoto(), as: "heic")

    let saved = try media.save(file, name: "IMG_1.heic", maxSize: nil, quality: nil, keepLocation: true)

    XCTAssertEqual(saved.name, "IMG_1.jpg")
    XCTAssertEqual(saved.mimeType, "image/jpeg")
    XCTAssertEqual(
      try Data(contentsOf: URL(fileURLWithPath: saved.path)),
      try media.encodeJPEG(source(sidewaysPhoto()), maxSize: nil, quality: 1))
  }

  func testRemovesTheLocationAndKeepsTheOrientation() throws {
    let file = try picked(sidewaysPhoto(), as: "jpg")

    let saved = try media.save(file, name: "a.jpg", maxSize: nil, quality: nil, keepLocation: false)
    let properties = self.properties(of: try Data(contentsOf: URL(fileURLWithPath: saved.path)))

    XCTAssertNil(properties[kCGImagePropertyGPSDictionary])
    XCTAssertEqual(properties[kCGImagePropertyOrientation] as? Int, 6)
    XCTAssertEqual(properties[kCGImagePropertyPixelWidth] as? Int, 400)
  }

  func testSavesAMotionPhotoWithoutItsVideo() throws {
    for text in ["GCamera:MotionPhoto=\"1\"", "GCamera:MicroVideo=\"1\""] {
      let motion = sidewaysPhoto() + Data(text.utf8) + Data("the video".utf8)
      let file = try picked(motion, as: "jpg")

      let saved = try media.save(file, name: "a.jpg", maxSize: nil, quality: nil, keepLocation: false)
      let jpeg = try Data(contentsOf: URL(fileURLWithPath: saved.path))
      XCTAssertEqual(saved.mimeType, "image/jpeg")
      XCTAssertNil(jpeg.range(of: Data("the video".utf8)))
      XCTAssertNil(properties(of: jpeg)[kCGImagePropertyGPSDictionary])
      XCTAssertEqual(size(of: jpeg).0, 200)

      let kept = try media.save(file, name: "a.jpg", maxSize: nil, quality: nil, keepLocation: true)
      XCTAssertEqual(try Data(contentsOf: URL(fileURLWithPath: kept.path)), motion)
    }
  }

  func testKeepsTheLocationWhenAsked() throws {
    let file = try picked(sidewaysPhoto(), as: "jpg")

    let saved = try media.save(file, name: "a.jpg", maxSize: nil, quality: nil, keepLocation: true)

    XCTAssertEqual(try Data(contentsOf: URL(fileURLWithPath: saved.path)), sidewaysPhoto())
  }

  func testLeavesNothingBehindForAPhotoItCanNotDecode() throws {
    let file = try picked(Data("not a photo".utf8), as: "jpg")

    XCTAssertThrowsError(try media.save(file, name: "a.jpg", maxSize: 100, quality: nil, keepLocation: false)) {
      XCTAssertEqual($0.localizedDescription, "the photo could not be decoded")
    }
    XCTAssertEqual((try? FileManager.default.contentsOfDirectory(atPath: media.folder.path)) ?? [], [])
  }

  func testSavesAVideoAsItIs() throws {
    let source = FileManager.default.temporaryDirectory.appendingPathComponent("clip.mov")
    try Data([1, 2, 3]).write(to: source)
    defer { try? FileManager.default.removeItem(at: source) }

    let saved = try media.save(source, name: "Beach.mov", maxSize: 100, quality: 0.8, keepLocation: false)

    XCTAssertEqual(saved.name, "Beach.mov")
    XCTAssertEqual(saved.mimeType, "video/quicktime")
    XCTAssertEqual(try Data(contentsOf: URL(fileURLWithPath: saved.path)), Data([1, 2, 3]))
    XCTAssertTrue(saved.path.hasPrefix(media.folder.path))
  }

  func testMovesARecordingOutOfTheWay() throws {
    let source = FileManager.default.temporaryDirectory.appendingPathComponent("\(UUID().uuidString).mov")
    try Data([7, 8]).write(to: source)

    let saved = try media.move(source, name: "video-1.mov")

    XCTAssertFalse(FileManager.default.fileExists(atPath: source.path))
    XCTAssertEqual(try Data(contentsOf: URL(fileURLWithPath: saved.path)), Data([7, 8]))
    XCTAssertEqual(saved.mimeType, "video/quicktime")
  }

  func testRejectsAFileThatIsNotAPhoto() {
    XCTAssertThrowsError(try media.encodeJPEG(source(Data("not a photo".utf8)), maxSize: 100, quality: 0.8))
  }
}

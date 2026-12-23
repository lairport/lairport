import AVFoundation
import Media
import Photos
import PhotosUI
import SwiftRs
import Tauri
import UIKit
import UniformTypeIdentifiers
import WebKit

struct PhotoArgs: Decodable {
  var camera: String?
  var maxSize: Int?
  var quality: Double?
  var keepLocation: Bool?
}

struct VideoArgs: Decodable {
  var camera: String?
  var maxDuration: Double?
}

struct PickArgs: Decodable {
  var type: String?
  var limit: Int?
  var multiple: Bool?
  var maxSize: Int?
  var quality: Double?
  var keepLocation: Bool?
}

struct SaveArgs: Decodable {
  let path: String
  let name: String
  let mimeType: String
}

/// The call the open camera or picker answers, with how to save what it returns.
struct Pending {
  let invoke: Invoke
  var maxSize: Int?
  var quality: Double?
  var keepLocation = false
}

/// A photo or video the camera or the picker returned, and how to save it.
struct Item {
  let name: String
  let save: (Pending) throws -> Media.Saved
}

class CameraPlugin: Plugin {
  let media = Media.cache

  /// The open camera or picker's call. Only touched on the main thread.
  private var pending: Pending?
  private weak var webview: WKWebView?

  public override func load(webview: WKWebView) {
    self.webview = webview
    media.clear()
  }

  @objc func takePhoto(_ invoke: Invoke) throws {
    let args = try invoke.parseArgs(PhotoArgs.self)
    // UIKit gives the photo without its location, so there is none to keep.
    let call = Pending(invoke: invoke, maxSize: args.maxSize, quality: args.quality)
    openCamera(call, video: false, front: args.camera == "front") { picker in
      picker.mediaTypes = [UTType.image.identifier]
    }
  }

  @objc func recordVideo(_ invoke: Invoke) throws {
    let args = try invoke.parseArgs(VideoArgs.self)
    // Recording asks for the microphone too, and iOS ends an app that has no reason for it.
    guard Bundle.main.object(forInfoDictionaryKey: "NSMicrophoneUsageDescription") != nil else {
      invoke.reject(
        "Recording video needs a reason to show your users for the microphone. Add microphone = \"...\" under [permissions] in lairport.toml, then run `lairport sync` and rebuild the app.",
        code: "noReason")
      return
    }
    openCamera(Pending(invoke: invoke), video: true, front: args.camera == "front") {
      picker in
      picker.mediaTypes = [UTType.movie.identifier]
      picker.videoQuality = .typeHigh
      if let seconds = args.maxDuration {
        picker.videoMaximumDuration = seconds
      }
    }
  }

  @objc func pick(_ invoke: Invoke) throws {
    let args = try invoke.parseArgs(PickArgs.self)
    let call = Pending(invoke: invoke, maxSize: args.maxSize, quality: args.quality, keepLocation: args.keepLocation ?? false)

    // The system picker runs outside the app, so the photo library needs no permission.
    var configuration = PHPickerConfiguration()
    configuration.selectionLimit = args.multiple == true ? (args.limit ?? 0) : 1
    configuration.preferredAssetRepresentationMode = .current
    switch args.type {
    case "video": configuration.filter = .videos
    case "any": configuration.filter = .any(of: [.images, .videos])
    default: configuration.filter = .images
    }

    DispatchQueue.main.async {
      let picker = PHPickerViewController(configuration: configuration)
      picker.delegate = self
      picker.presentationController?.delegate = self
      self.present(picker, for: call)
    }
  }

  /// Adds a photo or video to the photo library with add-only access, which never shows the app
  /// the user's other photos. Resolves with the asset's local identifier.
  @objc func save(_ invoke: Invoke) throws {
    let args = try invoke.parseArgs(SaveArgs.self)
    // iOS ends an app that asks for the photo library without a reason.
    guard Bundle.main.object(forInfoDictionaryKey: "NSPhotoLibraryAddUsageDescription") != nil else {
      invoke.reject(
        "Saving to the photo library needs a reason to show your users. Add save_photos = \"...\" under [permissions] in lairport.toml, then run `lairport sync` and rebuild the app.",
        code: "noReason")
      return
    }
    let file = URL(fileURLWithPath: args.path)
    let video = args.mimeType.hasPrefix("video/")

    PHPhotoLibrary.requestAuthorization(for: .addOnly) { status in
      guard status == .authorized || status == .limited else {
        invoke.reject(
          "The photo library isn't allowed. Your user can allow it in the app's page in Settings, which native.device.openSettings() opens.",
          code: "permissionDenied")
        return
      }
      var id: String?
      PHPhotoLibrary.shared().performChanges({
        let request = PHAssetCreationRequest.forAsset()
        let options = PHAssetResourceCreationOptions()
        options.originalFilename = args.name
        request.addResource(with: video ? .video : .photo, fileURL: file, options: options)
        id = request.placeholderForCreatedAsset?.localIdentifier
      }) { saved, error in
        if saved, let id = id {
          invoke.resolve(["id": id])
        } else {
          invoke.reject(
            "The photo or video could not be saved to the photo library: \(error?.localizedDescription ?? "unknown error")",
            code: "unavailable")
        }
      }
    }
  }

  /// Whether the user allows the camera, without asking.
  @objc public override func checkPermissions(_ invoke: Invoke) {
    guard hasCameraReason(invoke) else { return }
    switch AVCaptureDevice.authorizationStatus(for: .video) {
    case .authorized: invoke.resolve(["camera": "granted"])
    case .notDetermined: invoke.resolve(["camera": "prompt"])
    default: invoke.resolve(["camera": "denied"])
    }
  }

  /// Asks for the camera without opening it. iOS asks once, then gives the same answer again.
  @objc public override func requestPermissions(_ invoke: Invoke) {
    guard hasCameraReason(invoke) else { return }
    AVCaptureDevice.requestAccess(for: .video) { _ in self.checkPermissions(invoke) }
  }

  /// Rejects the call when the app gives no reason for the camera, as iOS then ends an app that asks.
  private func hasCameraReason(_ invoke: Invoke) -> Bool {
    if Bundle.main.object(forInfoDictionaryKey: "NSCameraUsageDescription") != nil { return true }
    invoke.reject(
      "The camera needs a reason to show your users. Add camera = \"...\" under [permissions] in lairport.toml, then run `lairport sync` and rebuild the app.",
      code: "noReason")
    return false
  }

  /// Opens the camera once the user allows it.
  private func openCamera(
    _ call: Pending, video: Bool, front: Bool, configure: @escaping (UIImagePickerController) -> Void
  ) {
    let invoke = call.invoke
    guard hasCameraReason(invoke) else { return }
    guard UIImagePickerController.isSourceTypeAvailable(.camera) else {
      invoke.reject("This device has no camera.", code: "unavailable")
      return
    }

    AVCaptureDevice.requestAccess(for: .video) { allowed in
      DispatchQueue.main.async {
        guard allowed else {
          invoke.reject(
            "The camera isn't allowed. Your user can allow it in the app's page in Settings, which native.device.openSettings() opens.",
            code: "permissionDenied")
          return
        }
        let picker = UIImagePickerController()
        picker.sourceType = .camera
        configure(picker)
        if front && UIImagePickerController.isCameraDeviceAvailable(.front) {
          picker.cameraDevice = .front
        }
        picker.delegate = self
        picker.presentationController?.delegate = self
        self.present(picker, for: call)
      }
    }
  }

  /// Presents the camera or picker, unless one is open.
  private func present(_ controller: UIViewController, for call: Pending) {
    guard pending == nil else {
      call.invoke.reject("The camera or photo picker is already open.", code: "busy")
      return
    }
    guard let presenter = self.presenter(for: call.invoke) else {
      call.invoke.reject("The app has no screen to open the camera on.", code: "unavailable")
      return
    }
    pending = call
    presenter.present(controller, animated: true)
  }

  /// The controller to present from, over whatever is on screen, such as a dialog. A call that names
  /// its webview gets that webview's screen or none, never another one.
  private func presenter(for invoke: Invoke) -> UIViewController? {
    if invoke.isContextual { return invoke.presentingViewController() }
    var presenter = manager.viewController ?? webview?.window?.rootViewController
    while let presented = presenter?.presentedViewController, !presented.isBeingDismissed {
      presenter = presented
    }
    return presenter
  }

  /// Saves each item off the main thread, one at a time, and answers the pending call with the
  /// files, and with the name of each item that failed.
  private func finish(_ items: [Item]) {
    guard let call = pending else { return }
    pending = nil
    DispatchQueue.global(qos: .userInitiated).async {
      var files: [[String: String]] = []
      var failed: [[String: String]] = []
      for item in items {
        do {
          let saved = try item.save(call)
          files.append(["path": saved.path, "name": saved.name, "mimeType": saved.mimeType])
        } catch {
          Logger.error("A photo or video could not be saved: \(error)")
          failed.append(["name": item.name, "message": error.localizedDescription])
        }
      }
      call.invoke.resolve(["files": files, "failed": failed])
    }
  }

  /// A photo the camera took as an upright JPEG, no wider or taller than `maxSize`. It is drawn and
  /// encoded once.
  private func encode(_ image: UIImage, maxSize: Int?, quality: Double?) -> Data {
    let width = image.size.width * image.scale
    let height = image.size.height * image.scale
    let scale = min(1, CGFloat(maxSize ?? Int.max) / max(width, height))
    let size = CGSize(width: max(1, (width * scale).rounded()), height: max(1, (height * scale).rounded()))
    let format = UIGraphicsImageRendererFormat.preferred()
    format.scale = 1
    format.opaque = true
    return UIGraphicsImageRenderer(size: size, format: format)
      .jpegData(withCompressionQuality: CGFloat(quality ?? (maxSize == nil ? 1 : 0.8))) { _ in
        image.draw(in: CGRect(origin: .zero, size: size))
      }
  }
}

extension CameraPlugin: UIImagePickerControllerDelegate, UINavigationControllerDelegate,
  UIAdaptivePresentationControllerDelegate
{
  func imagePickerController(
    _ picker: UIImagePickerController, didFinishPickingMediaWithInfo info: [UIImagePickerController.InfoKey: Any]
  ) {
    picker.dismiss(animated: true)
    let stamp = Int(Date().timeIntervalSince1970 * 1000)

    if let movie = info[.mediaURL] as? URL {
      // Moved here, before the picker is released and UIKit deletes its file.
      let moved = Result { try self.media.move(movie, name: "video-\(stamp).mov") }
      finish([Item(name: "video-\(stamp).mov") { _ in try moved.get() }])
    } else if let image = info[.originalImage] as? UIImage {
      let name = "photo-\(stamp).jpg"
      let photo = Item(name: name) { call in
        try self.media.savePhoto(self.encode(image, maxSize: call.maxSize, quality: call.quality), name: name)
      }
      finish([photo])
    } else {
      finish([])
    }
  }

  func imagePickerControllerDidCancel(_ picker: UIImagePickerController) {
    picker.dismiss(animated: true)
    finish([])
  }

  /// The user swiped the picker away.
  func presentationControllerDidDismiss(_ presentationController: UIPresentationController) {
    finish([])
  }
}

extension CameraPlugin: PHPickerViewControllerDelegate {
  func picker(_ picker: PHPickerViewController, didFinishPicking results: [PHPickerResult]) {
    picker.dismiss(animated: true)

    finish(
      results.map { result -> Item in
        let provider = result.itemProvider
        return Item(name: provider.suggestedName ?? "photo or video") { try self.load(provider, for: $0) }
      })
  }

  /// Saves one picked item, waiting for it, so memory holds one photo at a time.
  private func load(_ provider: NSItemProvider, for call: Pending) throws -> Media.Saved {
    let types = [UTType.movie, UTType.image]
    guard let type = types.first(where: { provider.hasItemConformingToTypeIdentifier($0.identifier) }) else {
      throw MediaError.unsupported
    }
    let loaded = DispatchSemaphore(value: 0)
    var saved: Result<Media.Saved, Error> = .failure(MediaError.undecodable)
    provider.loadFileRepresentation(forTypeIdentifier: type.identifier) { url, error in
      // The picker's file is deleted once this returns, so it is saved here.
      saved = Result {
        guard let url = url else { throw error ?? MediaError.undecodable }
        let name = (provider.suggestedName ?? "media") + "." + url.pathExtension
        return try self.media.save(
          url, name: name, maxSize: call.maxSize, quality: call.quality, keepLocation: call.keepLocation)
      }
      loaded.signal()
    }
    loaded.wait()
    return try saved.get()
  }
}

@_cdecl("init_plugin_lairport_camera")
func initPlugin() -> Plugin {
  return CameraPlugin()
}

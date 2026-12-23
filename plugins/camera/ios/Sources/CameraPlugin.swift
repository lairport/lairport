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
}

struct SaveArgs: Decodable {
  let path: String
  let name: String
  let mimeType: String
}

/// The call the open camera or picker answers, with how to save what it returns.
struct Pending {
  let invoke: Invoke
  let maxSize: Int?
  let quality: Double
}

class CameraPlugin: Plugin {
  let media = Media.cache

  /// The open camera or picker's call. Only touched on the main thread.
  private var pending: Pending?

  public override func load(webview: WKWebView) {
    media.clear()
  }

  @objc func takePhoto(_ invoke: Invoke) throws {
    let args = try invoke.parseArgs(PhotoArgs.self)
    let call = Pending(invoke: invoke, maxSize: args.maxSize, quality: args.quality ?? 0.8)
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
    openCamera(Pending(invoke: invoke, maxSize: nil, quality: 1), video: true, front: args.camera == "front") {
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
    let call = Pending(invoke: invoke, maxSize: args.maxSize, quality: args.quality ?? 0.8)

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

  /// Presents over whatever is on screen, such as a dialog, unless the camera or picker is open.
  private func present(_ controller: UIViewController, for call: Pending) {
    guard pending == nil else {
      call.invoke.reject("The camera or photo picker is already open.", code: "busy")
      return
    }
    var presenter = manager.viewController
    while let presented = presenter?.presentedViewController, !presented.isBeingDismissed {
      presenter = presented
    }
    guard let presenter = presenter else {
      call.invoke.reject("The app has no screen to open the camera on.", code: "unavailable")
      return
    }
    pending = call
    presenter.present(controller, animated: true)
  }

  /// Answers the pending call with the files `save` writes off the main thread, or rejects it
  /// when saving failed.
  private func finish(_ save: @escaping (Pending) throws -> [Media.Saved]) {
    guard let call = pending else { return }
    pending = nil
    DispatchQueue.global(qos: .userInitiated).async {
      do {
        let files = try save(call).map { ["path": $0.path, "name": $0.name, "mimeType": $0.mimeType] }
        call.invoke.resolve(["files": files])
      } catch {
        call.invoke.reject("The photo or video could not be saved: \(error)", code: "unreadable")
      }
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
      finish { _ in [try moved.get()] }
    } else if let image = info[.originalImage] as? UIImage {
      finish { call in
        guard let data = image.jpegData(compressionQuality: 1) else { throw MediaError.undecodable }
        return [try self.media.savePhoto(data, name: "photo-\(stamp).jpg", maxSize: call.maxSize, quality: call.quality)]
      }
    } else {
      finish { _ in [] }
    }
  }

  func imagePickerControllerDidCancel(_ picker: UIImagePickerController) {
    picker.dismiss(animated: true)
    finish { _ in [] }
  }

  /// The user swiped the picker away.
  func presentationControllerDidDismiss(_ presentationController: UIPresentationController) {
    finish { _ in [] }
  }
}

extension CameraPlugin: PHPickerViewControllerDelegate {
  func picker(_ picker: PHPickerViewController, didFinishPicking results: [PHPickerResult]) {
    picker.dismiss(animated: true)

    finish { call in
      // The picker's files are deleted once each handler returns, so each is saved inside it.
      var saved = [Media.Saved?](repeating: nil, count: results.count)
      var failure: Error?
      let lock = NSLock()
      let group = DispatchGroup()
      for (index, result) in results.enumerated() {
        let provider = result.itemProvider
        let type = [UTType.movie, UTType.image].first { provider.hasItemConformingToTypeIdentifier($0.identifier) }
        guard let type = type else { continue }
        group.enter()
        provider.loadFileRepresentation(forTypeIdentifier: type.identifier) { url, error in
          defer { group.leave() }
          do {
            guard let url = url else { throw error ?? MediaError.undecodable }
            let name = (provider.suggestedName ?? "media") + "." + url.pathExtension
            let file = try self.media.save(url, name: name, maxSize: call.maxSize, quality: call.quality)
            lock.lock()
            saved[index] = file
            lock.unlock()
          } catch {
            lock.lock()
            failure = error
            lock.unlock()
          }
        }
      }
      group.wait()
      if let failure = failure {
        throw failure
      }
      return saved.compactMap { $0 }
    }
  }
}

@_cdecl("init_plugin_camera")
func initPlugin() -> Plugin {
  return CameraPlugin()
}

import AVFoundation
import Media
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

class CameraPlugin: Plugin {
  let media = Media.cache

  /// The call the open camera or picker answers, and how to save what it returns.
  private var pending: Invoke?
  private var maxSize: Int?
  private var quality = 0.8

  public override func load(webview: WKWebView) {
    media.clear()
  }

  @objc func takePhoto(_ invoke: Invoke) throws {
    let args = try invoke.parseArgs(PhotoArgs.self)
    openCamera(invoke, video: false, front: args.camera == "front") { picker in
      self.maxSize = args.maxSize
      self.quality = args.quality ?? 0.8
      picker.mediaTypes = [UTType.image.identifier]
    }
  }

  @objc func recordVideo(_ invoke: Invoke) throws {
    let args = try invoke.parseArgs(VideoArgs.self)
    // Recording asks for the microphone too, and iOS ends an app that has no reason for it.
    guard Bundle.main.object(forInfoDictionaryKey: "NSMicrophoneUsageDescription") != nil else {
      invoke.reject(
        "Recording video needs a reason to show your users for the microphone. Add microphone = \"...\" under [permissions] in mobile.toml, then run `lairport sync` and rebuild the app."
      )
      return
    }
    openCamera(invoke, video: true, front: args.camera == "front") { picker in
      picker.mediaTypes = [UTType.movie.identifier]
      picker.videoQuality = .typeHigh
      if let seconds = args.maxDuration {
        picker.videoMaximumDuration = seconds
      }
    }
  }

  @objc func pick(_ invoke: Invoke) throws {
    let args = try invoke.parseArgs(PickArgs.self)
    maxSize = args.maxSize
    quality = args.quality ?? 0.8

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
      self.present(picker, for: invoke)
    }
  }

  /// Opens the camera once the user allows it, or resolves with nothing when they don't.
  private func openCamera(
    _ invoke: Invoke, video: Bool, front: Bool, configure: @escaping (UIImagePickerController) -> Void
  ) {
    guard Bundle.main.object(forInfoDictionaryKey: "NSCameraUsageDescription") != nil else {
      invoke.reject(
        "The camera needs a reason to show your users. Add camera = \"...\" under [permissions] in mobile.toml, then run `lairport sync` and rebuild the app."
      )
      return
    }
    guard UIImagePickerController.isSourceTypeAvailable(.camera) else {
      invoke.reject("This device has no camera.")
      return
    }

    AVCaptureDevice.requestAccess(for: .video) { allowed in
      DispatchQueue.main.async {
        guard allowed else {
          invoke.resolve(["files": []])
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
        self.present(picker, for: invoke)
      }
    }
  }

  private func present(_ controller: UIViewController, for invoke: Invoke) {
    guard let presenter = manager.viewController else {
      invoke.reject("The app has no screen to open the camera on.")
      return
    }
    pending?.resolve(["files": []])
    pending = invoke
    presenter.present(controller, animated: true)
  }

  /// Answers the pending call with the saved files, or rejects it when saving failed.
  private func finish(_ save: @escaping () throws -> [Media.Saved]) {
    guard let invoke = pending else { return }
    pending = nil
    DispatchQueue.global(qos: .userInitiated).async {
      do {
        let files = try save().map { ["path": $0.path, "name": $0.name, "mimeType": $0.mimeType] }
        invoke.resolve(["files": files])
      } catch {
        invoke.reject("The photo or video could not be saved: \(error)")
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
      finish { [try self.media.save(movie, name: "video-\(stamp).mov", maxSize: nil, quality: 1)] }
    } else if let image = info[.originalImage] as? UIImage, let data = image.jpegData(compressionQuality: 1) {
      let (maxSize, quality) = (self.maxSize, self.quality)
      finish { [try self.media.savePhoto(data, name: "photo-\(stamp).jpg", maxSize: maxSize, quality: quality)] }
    } else {
      finish { [] }
    }
  }

  func imagePickerControllerDidCancel(_ picker: UIImagePickerController) {
    picker.dismiss(animated: true)
    finish { [] }
  }

  /// The user swiped the picker away.
  func presentationControllerDidDismiss(_ presentationController: UIPresentationController) {
    finish { [] }
  }
}

extension CameraPlugin: PHPickerViewControllerDelegate {
  func picker(_ picker: PHPickerViewController, didFinishPicking results: [PHPickerResult]) {
    picker.dismiss(animated: true)
    let (maxSize, quality) = (self.maxSize, self.quality)

    finish {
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
            let file = try self.media.save(url, name: name, maxSize: maxSize, quality: quality)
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

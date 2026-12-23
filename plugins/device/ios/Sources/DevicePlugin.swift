import AVFoundation
import SwiftRs
import Tauri
import UIKit
import WebKit

struct FlashlightArgs: Decodable {
  let on: Bool
}

class DevicePlugin: Plugin {
  /// A random ID made on first use, in a file iCloud and device backups leave out, so a
  /// reinstall, or a new phone restored from a backup, gets a new one.
  @objc func installId(_ invoke: Invoke) throws {
    let folder = try FileManager.default.url(
      for: .applicationSupportDirectory, in: .userDomainMask, appropriateFor: nil, create: true)
    var file = folder.appendingPathComponent("lairport-install-id")
    if let saved = try? String(contentsOf: file, encoding: .utf8), !saved.isEmpty {
      return invoke.resolve(["id": saved])
    }
    let id = UUID().uuidString.lowercased()
    try id.write(to: file, atomically: true, encoding: .utf8)
    var values = URLResourceValues()
    values.isExcludedFromBackup = true
    try? file.setResourceValues(values)
    invoke.resolve(["id": id])
  }

  /// The model identifier, such as `iPhone16,1`. The simulator names the phone it simulates.
  @objc func model(_ invoke: Invoke) {
    var system = utsname()
    uname(&system)
    let machine = withUnsafeBytes(of: &system.machine) { bytes in
      String(decoding: bytes.prefix(while: { $0 != 0 }), as: UTF8.self)
    }
    let simulated = ProcessInfo.processInfo.environment["SIMULATOR_MODEL_IDENTIFIER"]
    invoke.resolve(["manufacturer": "Apple", "model": simulated ?? machine, "simulator": simulated != nil])
  }

  @objc func battery(_ invoke: Invoke) {
    DispatchQueue.main.async {
      let device = UIDevice.current
      device.isBatteryMonitoringEnabled = true
      // The simulator has no battery, and reports -1 and unknown.
      let level: Any = device.batteryLevel < 0 ? NSNull() : Double(device.batteryLevel)
      let charging = device.batteryState == .charging || device.batteryState == .full
      invoke.resolve(["level": level, "charging": charging])
    }
  }

  @objc func flashlight(_ invoke: Invoke) throws {
    let args = try invoke.parseArgs(FlashlightArgs.self)
    guard let camera = AVCaptureDevice.default(for: .video), camera.hasTorch else {
      return invoke.resolve(["available": false])
    }
    do {
      try camera.lockForConfiguration()
      camera.torchMode = args.on ? .on : .off
      camera.unlockForConfiguration()
      invoke.resolve(["available": true])
    } catch {
      invoke.reject("The flashlight could not turn \(args.on ? "on" : "off"): \(error.localizedDescription)")
    }
  }

  @objc func openSettings(_ invoke: Invoke) {
    DispatchQueue.main.async {
      guard let url = URL(string: UIApplication.openSettingsURLString) else { return invoke.resolve() }
      UIApplication.shared.open(url)
      invoke.resolve()
    }
  }
}

@_cdecl("init_plugin_lairport_device")
func initPlugin() -> Plugin {
  return DevicePlugin()
}

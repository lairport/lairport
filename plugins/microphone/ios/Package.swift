// swift-tools-version:5.3

import PackageDescription

let package = Package(
  name: "lairport-microphone",
  platforms: [
    .macOS(.v11),
    .iOS(.v14),
  ],
  products: [
    .library(
      name: "lairport-microphone",
      type: .static,
      targets: ["lairport-microphone"])
  ],
  dependencies: [
    .package(name: "Tauri", path: "../.tauri/tauri-api")
  ],
  targets: [
    .target(
      name: "lairport-microphone",
      dependencies: [
        .byName(name: "Tauri")
      ],
      path: "Sources")
  ]
)

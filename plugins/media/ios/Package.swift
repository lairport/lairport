// swift-tools-version:5.3

import PackageDescription

let package = Package(
  name: "lairport-media",
  platforms: [
    .macOS(.v11),
    .iOS(.v14),
  ],
  products: [
    .library(
      name: "lairport-media",
      type: .static,
      targets: ["lairport-media"])
  ],
  dependencies: [
    .package(name: "Tauri", path: "../.tauri/tauri-api")
  ],
  targets: [
    .target(
      name: "lairport-media",
      dependencies: [
        .byName(name: "Tauri")
      ],
      path: "Sources")
  ]
)

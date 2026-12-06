// swift-tools-version:5.3

import PackageDescription

let package = Package(
  name: "lairport-browser",
  platforms: [
    .macOS(.v11),
    .iOS(.v14),
  ],
  products: [
    .library(
      name: "lairport-browser",
      type: .static,
      targets: ["lairport-browser"])
  ],
  dependencies: [
    .package(name: "Tauri", path: "../.tauri/tauri-api")
  ],
  targets: [
    .target(
      name: "lairport-browser",
      dependencies: [
        .byName(name: "Tauri")
      ],
      path: "Sources")
  ]
)

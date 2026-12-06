// swift-tools-version:5.3

import PackageDescription

let package = Package(
  name: "lairport-keyboard",
  platforms: [
    .macOS(.v11),
    .iOS(.v14),
  ],
  products: [
    .library(
      name: "lairport-keyboard",
      type: .static,
      targets: ["lairport-keyboard"])
  ],
  dependencies: [
    .package(name: "Tauri", path: "../.tauri/tauri-api")
  ],
  targets: [
    .target(
      name: "lairport-keyboard",
      dependencies: [
        .byName(name: "Tauri")
      ],
      path: "Sources")
  ]
)

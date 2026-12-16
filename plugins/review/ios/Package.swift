// swift-tools-version:5.3

import PackageDescription

let package = Package(
  name: "lairport-review",
  platforms: [
    .macOS(.v11),
    .iOS(.v14),
  ],
  products: [
    .library(
      name: "lairport-review",
      type: .static,
      targets: ["lairport-review"])
  ],
  dependencies: [
    .package(name: "Tauri", path: "../.tauri/tauri-api")
  ],
  targets: [
    .target(
      name: "lairport-review",
      dependencies: [
        .byName(name: "Tauri")
      ],
      path: "Sources")
  ]
)

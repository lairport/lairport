// swift-tools-version:5.3

import PackageDescription

let package = Package(
  name: "lairport-camera",
  platforms: [
    .macOS(.v11),
    .iOS(.v14),
  ],
  products: [
    .library(
      name: "lairport-camera",
      type: .static,
      targets: ["lairport-camera"])
  ],
  dependencies: [
    .package(name: "Tauri", path: "../.tauri/tauri-api")
  ],
  targets: [
    .target(
      name: "Media",
      path: "Media"),
    .target(
      name: "lairport-camera",
      dependencies: [
        .byName(name: "Tauri"),
        "Media",
      ],
      path: "Sources"),
    .testTarget(
      name: "MediaTests",
      dependencies: ["Media"],
      path: "Tests/MediaTests"),
  ]
)

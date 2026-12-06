// swift-tools-version: 6.0
import PackageDescription

let package = Package(
  name: "SyncBenchLab",
  platforms: [.iOS(.v17), .macOS(.v14)],
  products: [
    .library(name: "SyncBenchLab", targets: ["SyncBenchLab"])
  ],
  targets: [
    .binaryTarget(name: "LabFFIBinary", url: "https://github.com/sync-bench/sync-bench/releases/download/v0.1.4/LabFFI.xcframework.zip", checksum: "6ed3c2d04044049e39cde23b1227ca89ace1b19cee36bf98403c1b38040ba019"),
    .target(name: "LabFFI", dependencies: ["LabFFIBinary"], path: "apple/SyncBenchLab/Sources/LabFFI"),
    .target(name: "SyncBenchLab", dependencies: ["LabFFI"], path: "apple/SyncBenchLab/Sources/SyncBenchLab"),
    .testTarget(
      name: "SyncBenchLabTests", dependencies: ["SyncBenchLab", "LabFFI"],
      path: "apple/SyncBenchLab/Tests/SyncBenchLabTests"),
  ]
)

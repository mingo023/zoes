// swift-tools-version:5.9
import PackageDescription

let package = Package(
    name: "AnywhereNotch",
    platforms: [.macOS(.v13)],
    products: [
        .executable(name: "anywhere-notch", targets: ["AnywhereNotch"]),
        .executable(name: "zoes-update", targets: ["ZoesUpdate"]),
    ],
    targets: [
        .executableTarget(name: "AnywhereNotch"),
        .executableTarget(name: "ZoesUpdate"),
        .testTarget(name: "ZoesUpdateTests", dependencies: ["ZoesUpdate"]),
        .testTarget(name: "AnywhereNotchTests", dependencies: ["AnywhereNotch"]),
    ]
)

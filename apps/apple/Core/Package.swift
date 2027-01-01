// swift-tools-version: 6.0
// What the apps share, made from ../../core by build-core.sh.
import PackageDescription

let package = Package(
    name: "PorchsideCore",
    platforms: [.iOS(.v18), .tvOS(.v18)],
    products: [.library(name: "PorchsideCore", targets: ["PorchsideCore"])],
    targets: [
        .binaryTarget(name: "PorchsideCoreFFI", path: "PorchsideCoreFFI.xcframework"),
        .target(name: "PorchsideCore", dependencies: ["PorchsideCoreFFI"], path: "Sources"),
    ],
    swiftLanguageModes: [.v5]
)

// swift-tools-version: 5.9
import Foundation
import PackageDescription

// Rust core (rust/omni-core): Tools/build_rust_core.sh builds libomni_core.a into
// .build-rust/lib and generates the UniFFI Swift bindings used by OmniRustCore.
let rustLibDir = URL(fileURLWithPath: #filePath).deletingLastPathComponent()
    .appendingPathComponent(".build-rust/lib").path

let package = Package(
    name: "HDTE_Masterpiece",
    platforms: [
        .macOS(.v14)
    ],
    products: [
        .library(name: "OmniCore", targets: ["OmniCore"]),
        .library(name: "OmniDesignSystem", targets: ["OmniDesignSystem"]),
        .library(name: "OmniUI", targets: ["OmniUI"]),
        .library(name: "OmniKit", targets: ["OmniKit"]),
        .library(name: "OmniWidgets", targets: ["OmniWidgets"]),
        .library(name: "OmniData", targets: ["OmniData"]),
        .library(name: "OmniCoordinator", targets: ["OmniCoordinator"]),
        .executable(name: "OmniversalApp", targets: ["OmniversalApp"]),
    ],
    targets: [
        // MARK: - Rust core (UniFFI)
        .target(
            name: "omni_coreFFI", // generated C header + modulemap for the Rust static library
            path: "Sources/omni_coreFFI",
            publicHeadersPath: "include"
        ),
        .target(
            name: "OmniRustCore", // generated UniFFI Swift bindings
            dependencies: ["omni_coreFFI"],
            path: "Sources/OmniRustCore",
            linkerSettings: [.unsafeFlags(["-L", rustLibDir, "-lomni_core"])]
        ),

        // MARK: - Core Engine
        .target(
            name: "OmniCoreTypes",
            path: "Sources/OmniCore/Include",
            publicHeadersPath: "."
        ),
        .target(
            name: "OmniCore",
            dependencies: ["OmniCoreTypes", "OmniRustCore"],
            path: "Sources/OmniCore",
            exclude: [
                "Include", 
                "Documentation", 
                "Resources", 
                "Compute/Math", 
                "Rendering/Primitives", 
                "Simulation",
                // Compiled once via #include in Meshlet.metal; standalone they duplicate symbols (xcodebuild/air-lld).
                "Rendering/Shaders/Render/PBR.metal",
                "Rendering/Shaders/Render/Iridescence.metal",
                "Rendering/Shaders/Render/Refraction.metal",
                // Byte-identical copies of ForceVisible.metal / SimpleTerrain.metal.
                "Rendering/Shaders/ForceVisible 2.metal",
                "Rendering/Shaders/SimpleTerrain 2.metal"
            ],
            resources: [
                .process("Rendering/Shaders"),
                .process("Resources")
            ]
        ),
        .target(
            name: "OmniMath", // Mapped to Compute/Math
            dependencies: ["OmniCore", "OmniCoreTypes", "OmniRustCore"],
            path: "Sources/OmniCore/Compute/Math",
            exclude: ["Kernels"], // Processed as resource
            resources: [
                .process("Kernels")
            ]
        ),
        .target(
            name: "OmniGeometry", // Mapped to Rendering/Primitives
            dependencies: ["OmniCore"],
            path: "Sources/OmniCore/Rendering/Primitives",
            resources: [
                .process("Shaders") 
            ]
        ),
        .target(
            name: "OmniStochastic", // Mapped to Simulation
            dependencies: ["OmniCore", "OmniRustCore"],
            path: "Sources/OmniCore/Simulation",
             resources: [
                .process("Kernels")
            ]
        ),
        
        // MARK: - Middleware (OmniKit)
        .target(
            name: "OmniKit",
            dependencies: ["OmniCore", "OmniCoreTypes", "OmniGeometry", "OmniMath"],
            path: "Sources/OmniKit"
        ),
        
        // MARK: - Design System & UI (OmniUI)
        .target(
            name: "OmniUI",  // Formerly OmniDesignSystem - The Frontend Layer
            dependencies: ["OmniCore", "OmniKit"], // Depends on Kit for Theme
            path: "Sources/OmniUI"
        ),
        .target(
            name: "OmniDesignSystem", // Legacy Alias, kept for build safety
            dependencies: ["OmniUI"],
            path: "Sources/OmniDesignSystem",
            resources: [.process("Materials")]
        ),
        
        // MARK: - Data Layer
        .target(
            name: "OmniData",
            dependencies: ["OmniCore", "OmniRustCore"],
            path: "Sources/OmniData"
        ),
        
        // MARK: - Widgetry (Implementations)
        .target(
            name: "OmniWidgets",
            dependencies: [
                "OmniCore", 
                "OmniUI", 
                "OmniKit",
                "OmniDesignSystem",
                "OmniData",
                "OmniStochastic"
            ],
            path: "Sources/OmniWidgets",
            exclude: ["Extension"] // Widget extension has @main, conflicts with App
        ),
        
        // MARK: - Coordinator
        .target(
            name: "OmniCoordinator",
            dependencies: [
                "OmniCore",
                "OmniKit", // New dependency
                "OmniUI",  // New dependency
                "OmniGeometry",
                "OmniStochastic",
                "OmniMath",
                "OmniCoreTypes",
                "OmniWidgets"
            ],
            path: "Sources/OmniCoordinator"
        ),
        
        // MARK: - App
        .executableTarget(
            name: "OmniversalApp",
            dependencies: [
                "OmniCore",
                "OmniUI",
                "OmniKit",
                "OmniCoordinator",
                "OmniWidgets",
                "OmniData"
            ],
            path: "Sources/OmniversalApp",
            resources: [.copy("Resources")]
        ),
        
        // MARK: - Tests
        .testTarget(
            name: "OmniCoreTests",
            dependencies: ["OmniCore", "OmniStochastic"],
            path: "Tests/OmniCoreTests"
        ),
        .testTarget(
            name: "OmniDesignSystemTests",
            dependencies: ["OmniUI", "OmniCore"],
            path: "Tests/OmniUITests"
        ),
        .testTarget(
            name: "OmniRustCoreTests", // old-Swift-vs-Rust parity + end-to-end
            dependencies: ["OmniData", "OmniCore", "OmniMath", "OmniStochastic", "OmniRustCore"],
            path: "Tests/OmniRustCoreTests"
        ),
        .testTarget(
            name: "OmniDataTests",
            dependencies: ["OmniData", "OmniWidgets"],
            path: "Tests/OmniDataTests",
            resources: [.copy("Fixtures")]
        )
    ]
)

// swift-tools-version: 6.2
import PackageDescription

let package = Package(
    name: "ClickCueMLX",
    platforms: [.macOS(.v14)],
    products: [.executable(name: "clickcue-mlx", targets: ["ClickCueWorker"])],
    dependencies: [
        .package(
            url: "https://github.com/Liquid4All/3p-mlx-swift-lm",
            revision: "5625f85e493e3f5a75589ee98d3d831ef478b506"
        ),
        .package(url: "https://github.com/huggingface/swift-transformers", exact: "1.4.0"),
        .package(url: "https://github.com/huggingface/swift-huggingface", exact: "1.0.2"),
    ],
    targets: [
        .executableTarget(
            name: "ClickCueWorker",
            dependencies: [
                .product(name: "MLXDecisions", package: "3p-mlx-swift-lm"),
                .product(name: "MLXHuggingFace", package: "3p-mlx-swift-lm"),
                .product(name: "MLXLMCommon", package: "3p-mlx-swift-lm"),
                .product(name: "Tokenizers", package: "swift-transformers"),
                .product(name: "HuggingFace", package: "swift-huggingface"),
            ]
        )
    ]
)

#if os(iOS)
import AVFoundation
import SwiftUI

/// Reads a picture made of squares with the camera.
struct CodeCamera: View {
    /// Says whether it was the right one.
    let onText: (String) -> Bool
    @Environment(\.dismiss) private var dismiss
    @State private var isAllowed: Bool?
    @State private var isWrong = false

    static var isThere: Bool { AVCaptureDevice.default(for: .video) != nil }

    var body: some View {
        NavigationStack {
            Group {
                if isAllowed == true {
                    Finder { text in isWrong = !onText(text) }.ignoresSafeArea()
                } else if isAllowed == false {
                    ContentUnavailableView(
                        "The camera isn't allowed", systemImage: "camera",
                        description: Text("Allow it in the Settings app, under Porchside.")
                    )
                }
            }
            .overlay(alignment: .bottom) {
                Text(isWrong ? "That picture is for something else." : "Point it at the picture on the other screen.")
                    .padding()
                    .background(.regularMaterial, in: .capsule)
                    .padding()
            }
            .toolbar {
                ToolbarItem(placement: .cancellationAction) { Button("Cancel") { dismiss() } }
            }
        }
        .task { isAllowed = await AVCaptureDevice.requestAccess(for: .video) }
    }

    private struct Finder: UIViewRepresentable {
        let onText: (String) -> Void

        func makeUIView(context: Context) -> FinderView { FinderView(onText: onText) }
        func updateUIView(_ view: FinderView, context: Context) { view.onText = onText }
        static func dismantleUIView(_ view: FinderView, coordinator: ()) { view.stop() }
    }

    private final class FinderView: UIView, @preconcurrency AVCaptureMetadataOutputObjectsDelegate {
        var onText: (String) -> Void
        private let session = AVCaptureSession()
        private var last = ""

        override static var layerClass: AnyClass { AVCaptureVideoPreviewLayer.self }

        init(onText: @escaping (String) -> Void) {
            self.onText = onText
            super.init(frame: .zero)
            guard let camera = AVCaptureDevice.default(for: .video), let input = try? AVCaptureDeviceInput(device: camera) else { return }
            let output = AVCaptureMetadataOutput()
            guard session.canAddInput(input), session.canAddOutput(output) else { return }
            session.addInput(input)
            session.addOutput(output)
            output.setMetadataObjectsDelegate(self, queue: .main)
            output.metadataObjectTypes = [.qr]
            let preview = layer as? AVCaptureVideoPreviewLayer
            preview?.session = session
            preview?.videoGravity = .resizeAspectFill
            run { $0.startRunning() }
        }

        required init?(coder: NSCoder) { nil }

        func stop() { run { $0.stopRunning() } }

        /// Starting takes a while, so it doesn't happen on the main thread.
        private func run(_ work: @escaping @Sendable (AVCaptureSession) -> Void) {
            nonisolated(unsafe) let session = session
            DispatchQueue.global(qos: .userInitiated).async { work(session) }
        }

        func metadataOutput(_ output: AVCaptureMetadataOutput, didOutput objects: [AVMetadataObject], from connection: AVCaptureConnection) {
            guard let text = (objects.first as? AVMetadataMachineReadableCodeObject)?.stringValue, text != last else { return }
            last = text
            onText(text)
        }
    }
}
#endif

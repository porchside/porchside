#if os(iOS)
import CoreTransferable
import PorchsideCore
import SwiftUI
import UniformTypeIdentifiers

/// A file on its way here.
@Observable
final class Fetching {
    let name: String
    let total: UInt64
    private(set) var got: UInt64 = 0
    @ObservationIgnored var task: Task<Void, Never>?

    init(name: String, total: UInt64) {
        self.name = name
        self.total = total
    }

    func run(_ address: String, server: Server) async throws -> URL {
        guard var request = URLRequest(address, headers: server.headers()) else { throw URLError(.badURL) }
        request.timeoutInterval = 120
        let progress = Progress { [weak self] in self?.got = $0 }
        let (file, answer) = try await Connection.shared.session.download(for: request, delegate: progress)
        let status = (answer as? HTTPURLResponse)?.statusCode ?? 0
        guard (200 ..< 300).contains(status) else {
            try server.check(status: UInt16(status), body: (try? Data(contentsOf: file)) ?? Data())
            throw URLError(.badServerResponse)
        }
        // With its own name, in a folder that the system empties by itself.
        let folder = FileManager.default.temporaryDirectory.appending(path: UUID().uuidString)
        try FileManager.default.createDirectory(at: folder, withIntermediateDirectories: true)
        let place = folder.appending(path: name.replacing("/", with: "-"))
        try FileManager.default.moveItem(at: file, to: place)
        return place
    }

    private nonisolated final class Progress: NSObject, URLSessionDownloadDelegate {
        let onGot: @MainActor (UInt64) -> Void

        init(onGot: @escaping @MainActor (UInt64) -> Void) {
            self.onGot = onGot
        }

        func urlSession(
            _ session: URLSession, downloadTask: URLSessionDownloadTask, didWriteData bytesWritten: Int64,
            totalBytesWritten: Int64, totalBytesExpectedToWrite: Int64
        ) {
            let onGot = onGot
            Task { @MainActor in onGot(UInt64(max(0, totalBytesWritten))) }
        }

        func urlSession(_ session: URLSession, downloadTask: URLSessionDownloadTask, didFinishDownloadingTo location: URL) {}
    }
}

struct FetchingView: View {
    let fetching: Fetching
    @State private var isSlow = false

    var body: some View {
        ZStack {
            if isSlow {
                VStack(spacing: 14) {
                    Text(fetching.name).fontWeight(.medium).lineLimit(1)
                    if fetching.total > 0 {
                        ProgressView(value: min(1, Double(fetching.got) / Double(fetching.total)))
                    } else {
                        ProgressView()
                    }
                    Text(formatSize(bytes: fetching.got)).font(.footnote).foregroundStyle(.muted)
                    Button("Cancel") { fetching.task?.cancel() }.frame(minHeight: 44)
                }
                .padding(22)
                .frame(maxWidth: 280)
                .background(.raised, in: .rect(cornerRadius: 22))
                .shadow(color: .black.opacity(0.2), radius: 24, y: 8)
            }
        }
        .task {
            // Most files are there before anyone could read this.
            try? await Task.sleep(for: .milliseconds(400))
            isSlow = !Task.isCancelled
        }
    }
}

struct Shared: Identifiable {
    let file: URL
    var id: URL { file }
}

/// The system's own sheet, which can also save files on the phone.
struct ShareSheet: UIViewControllerRepresentable {
    let files: [URL]

    func makeUIViewController(context: Context) -> UIActivityViewController {
        UIActivityViewController(activityItems: files, applicationActivities: nil)
    }

    func updateUIViewController(_ controller: UIActivityViewController, context: Context) {}
}

/// A photo or video as it is in the library, with its name.
nonisolated struct PickedPhoto: Transferable {
    let file: URL

    static var transferRepresentation: some TransferRepresentation {
        FileRepresentation(importedContentType: .item) { received in
            let folder = FileManager.default.temporaryDirectory.appending(path: UUID().uuidString)
            try FileManager.default.createDirectory(at: folder, withIntermediateDirectories: true)
            let place = folder.appending(path: received.file.lastPathComponent)
            try FileManager.default.copyItem(at: received.file, to: place)
            return PickedPhoto(file: place)
        }
    }
}
#endif

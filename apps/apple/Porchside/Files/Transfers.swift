import PorchsideCore
import SwiftUI

/// Everything that is on its way, from here or between devices.
@Observable
final class Transfers {
    struct Item: Identifiable {
        let id: String
        let name: String
        let way: String
        var total: UInt64
        var sent: UInt64 = 0
        var stage = CopyStage.running
        /// What went wrong, or something to know.
        var words = ""
    }

    private(set) var uploads: [Item] = []
    private(set) var copies: [Copying] = []
    var isOpen = false

    /// Gone once someone has signed out, while the last pieces still arrive.
    @ObservationIgnored private weak var home: Home?
    @ObservationIgnored private let server: Server
    @ObservationIgnored private var work: [String: Task<Void, Never>] = [:]
    @ObservationIgnored private var last: Task<Void, Never>?
    @ObservationIgnored private var watching: Task<Void, Never>?

    init(home: Home) {
        self.home = home
        server = home.server
    }

    /// Ends everything from here, because someone else is here now. Copies
    /// between devices go on without this app.
    func close() {
        home = nil
        watching?.cancel()
        for task in work.values { task.cancel() }
    }

    var all: [Item] {
        uploads + copies.map {
            Item(id: "copy \($0.id)", name: $0.name, way: "\($0.from) → \($0.to)", total: $0.total, sent: $0.copied, stage: $0.stage, words: $0.error ?? "")
        }
    }

    var active: [Item] { all.filter { $0.stage == .running } }

    var share: Double {
        let total = active.reduce(0) { $0 + $1.total }
        return total == 0 ? 0 : Double(active.reduce(0) { $0 + $1.sent }) / Double(total)
    }

    // Between devices

    func copy(from device: Int64, paths: [String], to other: Int64, folder: String) async throws {
        _ = try await server.copy(from: device, paths: paths, to: other, folder: folder)
        watch()
    }

    /// Follows copies until all of them have ended.
    func watch() {
        guard watching == nil, home != nil else { return }
        watching = Task {
            while !Task.isCancelled {
                if let now = try? await server.copies() {
                    let going = Set(copies.filter { $0.stage == .running }.map(\.id))
                    for copy in now where copy.stage == .failed && going.contains(copy.id) {
                        home?.say("\(copy.name): \(copy.error ?? "It couldn't be copied.")", isBad: true)
                    }
                    copies = now
                    guard now.contains(where: { $0.stage == .running }) else { break }
                    try? await Task.sleep(for: .milliseconds(800))
                } else {
                    // The connection may come back.
                    try? await Task.sleep(for: .seconds(4))
                }
            }
            watching = nil
        }
    }

    func cancel(_ item: Item) {
        if let task = work[item.id] {
            task.cancel()
            change(item.id) { $0.stage = .cancelled }
        } else if let id = Int64(item.id.dropFirst("copy ".count)) {
            Task { await home?.attempt { try await server.cancelCopy(id: id) } }
        }
    }

    private func change(_ id: String, _ how: (inout Item) -> Void) {
        guard let place = uploads.firstIndex(where: { $0.id == id }) else { return }
        how(&uploads[place])
    }

    #if os(iOS)
    // From here

    /// Sends files or folders, one after the other. Temporary ones are deleted
    /// after that.
    func send(_ files: [URL], to device: Device, folder: String, areTemporary: Bool = false) {
        guard home != nil else { return }
        for file in files {
            let id = "upload \(UUID())"
            uploads.insert(Item(id: id, name: file.lastPathComponent, way: "This \(UIDevice.current.localizedModel) → \(device.name)", total: 0), at: 0)
            let before = last
            let task = Task {
                defer {
                    if areTemporary { Passing.drop(file) }
                    work[id] = nil
                }
                let size = await Self.size(of: file)
                change(id) { $0.total = size }
                await before?.value
                guard !Task.isCancelled else { return }
                let extra = ExtraTime()
                await send(file, id: id, to: device, folder: folder)
                extra.end()
            }
            work[id] = task
            last = task
        }
    }

    private func send(_ file: URL, id: String, to device: Device, folder: String) async {
        let isScoped = file.startAccessingSecurityScopedResource()
        defer { if isScoped { file.stopAccessingSecurityScopedResource() } }
        let path = joinPath(folder: folder, name: file.lastPathComponent)
        do {
            var alreadyThere = 0
            if file.isFolder {
                try await makeFolder(path, on: device)
                var before: UInt64 = 0
                for (part, name) in await Self.parts(of: file) {
                    try Task.checkCancellation()
                    let place = joinPath(folder: path, name: name)
                    if part.isFolder {
                        try await makeFolder(place, on: device)
                    } else {
                        let start = before
                        if try await !put(part, on: device, path: place, { sent in self.change(id) { $0.sent = start + sent } }) { alreadyThere += 1 }
                        before += Self.bytes(in: part)
                    }
                }
            } else if try await !put(file, on: device, path: path, { sent in self.change(id) { $0.sent = sent } }) {
                throw Problem.Refused(status: 409, reason: "Something with this name is already there.")
            }
            change(id) {
                ($0.stage, $0.sent) = (.done, $0.total)
                if alreadyThere > 0 { $0.words = "Done, \(alreadyThere) \(alreadyThere == 1 ? "file was" : "files were") already there" }
            }
        } catch {
            guard !Task.isCancelled, let words = home?.words(for: error) else { return }
            change(id) { ($0.stage, $0.words) = (.failed, words) }
            home?.say("\(file.lastPathComponent): \(words)", isBad: true)
        }
    }

    private func makeFolder(_ path: String, on device: Device) async throws {
        do {
            try await server.newFolder(device: device.id, path: path)
        } catch Problem.Refused(status: 409, _) {
            // What is missing in a folder that is already there gets added to it.
        }
    }

    /// Says whether there wasn't something with this name already.
    private func put(_ file: URL, on device: Device, path: String, _ progress: @escaping @MainActor (UInt64) -> Void) async throws -> Bool {
        let address = server.uploadAddress(device: device.id, path: path, replace: false)
        guard var request = URLRequest(address, headers: server.headers()) else { return false }
        request.httpMethod = "PUT"
        request.timeoutInterval = 120
        do {
            let (body, answer) = try await Connection.shared.session.upload(for: request, fromFile: file, delegate: Progress(onSent: progress))
            let status = (answer as? HTTPURLResponse)?.statusCode ?? 0
            if status == 409 { return false }
            try server.check(status: UInt16(status), body: body)
            return true
        } catch is URLError {
            throw Problem.Unreachable(reason: "The connection was lost.")
        }
    }

    private nonisolated final class Progress: NSObject, URLSessionTaskDelegate {
        let onSent: @MainActor (UInt64) -> Void

        init(onSent: @escaping @MainActor (UInt64) -> Void) {
            self.onSent = onSent
        }

        func urlSession(
            _ session: URLSession, task: URLSessionTask, didSendBodyData bytesSent: Int64, totalBytesSent: Int64,
            totalBytesExpectedToSend: Int64
        ) {
            let onSent = onSent
            Task { @MainActor in onSent(UInt64(max(0, totalBytesSent))) }
        }
    }

    /// Everything in a folder with its path from there, folders before what is
    /// in them.
    @concurrent
    private nonisolated static func parts(of folder: URL) async -> [(URL, String)] {
        all(in: folder)
    }

    @concurrent
    private nonisolated static func size(of file: URL) async -> UInt64 {
        let isScoped = file.startAccessingSecurityScopedResource()
        defer { if isScoped { file.stopAccessingSecurityScopedResource() } }
        guard file.isFolder else { return bytes(in: file) }
        return all(in: file).reduce(0) { $1.0.isFolder ? $0 : $0 + bytes(in: $1.0) }
    }

    private nonisolated static func all(in folder: URL) -> [(URL, String)] {
        let found = FileManager.default.enumerator(at: folder, includingPropertiesForKeys: [.isDirectoryKey, .fileSizeKey, .isSymbolicLinkKey])
        let start = folder.standardizedFileURL.pathComponents.count
        return (found?.allObjects as? [URL] ?? [])
            .filter { (try? $0.resourceValues(forKeys: [.isSymbolicLinkKey]).isSymbolicLink) != true }
            .map { ($0, $0.standardizedFileURL.pathComponents.dropFirst(start).joined(separator: "/")) }
    }

    private nonisolated static func bytes(in file: URL) -> UInt64 {
        UInt64((try? file.resourceValues(forKeys: [.fileSizeKey]).fileSize) ?? 0)
    }
    #endif
}

#if os(iOS)
/// Keeps the app going for a while if someone switches to another. The system
/// ends apps that don't give it back in time.
private final class ExtraTime {
    private var id = UIBackgroundTaskIdentifier.invalid

    init() {
        id = UIApplication.shared.beginBackgroundTask { [weak self] in self?.end() }
    }

    func end() {
        guard id != .invalid else { return }
        UIApplication.shared.endBackgroundTask(id)
        id = .invalid
    }
}
#endif

nonisolated extension URL {
    var isFolder: Bool { (try? resourceValues(forKeys: [.isDirectoryKey]).isDirectory) == true }
}

/// Shows that something is on its way, wherever someone is in the app.
struct TransferPill: View {
    @Environment(Home.self) private var home

    var body: some View {
        @Bindable var transfers = home.transfers
        Group {
            if !transfers.active.isEmpty {
                Button { transfers.isOpen = true } label: {
                    HStack(spacing: Space.gap) {
                        Text("Sending \(transfers.active.count)")
                        ProgressView(value: min(1, transfers.share)).frame(width: Space.gap * 7)
                    }
                    .font(.callout.weight(.medium))
                    .padding(.horizontal, Space.gap * 1.4)
                    .padding(.vertical, Space.gap)
                }
                .buttonStyle(.whole)
                .background(.raised, in: .capsule)
                .shadow(color: .black.opacity(0.18), radius: 14, y: 5)
                .transition(.move(edge: .bottom).combined(with: .opacity))
            }
        }
        .animation(.spring(duration: 0.35), value: transfers.active.isEmpty)
        .paper(isPresented: $transfers.isOpen) { TransferList() }
        .task { transfers.watch() }
    }
}

struct TransferList: View {
    @Environment(Home.self) private var home

    var body: some View {
        Paper(title: "Transfers") {
            ForEach(home.transfers.all) { item in
                HStack {
                    VStack(alignment: .leading, spacing: 4) {
                        Text(item.name).fontWeight(.medium).lineLimit(1)
                        Text(item.way).font(.footnote).foregroundStyle(.muted)
                        if item.stage == .running {
                            ProgressView(value: min(1, Double(item.sent) / Double(max(1, item.total))))
                            Text("\(formatSize(bytes: item.sent)) of \(formatSize(bytes: item.total))").font(.footnote).foregroundStyle(.muted)
                        } else {
                            Text(words(for: item)).font(.footnote).foregroundStyle(item.stage == .failed ? .danger : .ink)
                        }
                    }
                    Spacer()
                    if item.stage == .running {
                        Button("Cancel \(item.name)", systemImage: "xmark") { home.transfers.cancel(item) }
                            .labelStyle(.iconOnly)
                            .frame(minWidth: 44, minHeight: 44)
                    }
                }
                .padding(Space.inset)
                .card()
            }
            if home.transfers.all.isEmpty { Text("Nothing has been sent yet.").foregroundStyle(.muted) }
        }
    }

    private func words(for item: Transfers.Item) -> String {
        guard item.words.isEmpty else { return item.words }
        return switch item.stage {
        case .running: ""
        case .done: "Done"
        case .failed: "Failed"
        case .cancelled: "Cancelled"
        }
    }
}

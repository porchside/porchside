import AVKit
import PorchsideCore
import SwiftUI

/// A file to look at without getting all of it first.
struct Viewing: Identifiable {
    let name: String
    let address: String
    let kind: FileKind

    var id: String { address }
}

struct Viewer: View {
    let what: Viewing
    @Environment(Home.self) private var home
    @Environment(\.dismiss) private var dismiss
    @State private var player: AVPlayer?
    @State private var text = ""
    @State private var isUnknown = false

    var body: some View {
        Group {
            switch what.kind {
            case .video, .audio:
                if isUnknown { unknown } else { VideoPlayer(player: player) }
            case .image:
                Photo(address: what.address, size: 1920, mode: .fit) { isMissing in
                    if isMissing {
                        Text("This picture can't be shown here.").foregroundStyle(.white)
                    } else {
                        ProgressView().tint(.white)
                    }
                }
            case .text:
                ScrollView {
                    Text(text.isEmpty ? "Opening…" : text)
                        .font(.system(.body, design: .monospaced))
                        .frame(maxWidth: .infinity, alignment: .leading)
                        .padding(Space.gap * 1.5)
                        #if os(tvOS)
                        .focusable()
                        #endif
                }
            default:
                unknown
            }
        }
        .frame(maxWidth: .infinity, maxHeight: .infinity)
        .background(what.kind == .text ? .ground : Color.black)
        .ignoresSafeArea(edges: what.kind == .text ? [] : .all)
        #if os(iOS)
        .overlay(alignment: .topLeading) {
            Button("Close", systemImage: "xmark") { dismiss() }
                .labelStyle(.iconOnly)
                .frame(width: 44, height: 44)
                .background(.regularMaterial, in: .circle)
                .padding()
        }
        #endif
        .task { await open() }
        .onDisappear { player?.pause() }
    }

    private var unknown: some View {
        ContentUnavailableView(what.name, systemImage: what.kind.icon, description: Text("This kind of file can't be shown here."))
            .environment(\.colorScheme, .dark)
    }

    private func open() async {
        switch what.kind {
        case .video, .audio:
            guard let asset = AVURLAsset(what.address, server: home.server) else { return }
            let canPlay = try? await asset.load(.isPlayable)
            guard !Task.isCancelled else { return }
            guard canPlay == true else {
                isUnknown = true
                return
            }
            Sound.turnOn()
            let player = AVPlayer(playerItem: AVPlayerItem(asset: asset))
            self.player = player
            player.play()
        case .text:
            var request = URLRequest(what.address, headers: home.server.headers())
            request?.setValue("bytes=0-199999", forHTTPHeaderField: "Range")
            guard let request, let (body, answer) = try? await Connection.shared.session.data(for: request) else {
                text = "This file couldn't be opened."
                return
            }
            let status = (answer as? HTTPURLResponse)?.statusCode ?? 0
            do {
                // There is no beginning of an empty file.
                if status != 416 { try home.server.check(status: UInt16(status), body: body) }
                text = body.isEmpty || status == 416 ? "This file is empty." : String(decoding: body, as: UTF8.self)
            } catch {
                text = home.words(for: error)
            }
        default:
            break
        }
    }
}

extension AVURLAsset {
    /// Something that only someone who is signed in can get.
    convenience init?(_ address: String, server: Server) {
        guard let url = URL(string: address), let host = url.host() else { return nil }
        let cookies = server.headers().filter { $0.name == "Cookie" }.compactMap { header -> HTTPCookie? in
            let parts = header.value.split(separator: "=", maxSplits: 1).map(String.init)
            guard parts.count == 2 else { return nil }
            return HTTPCookie(properties: [.name: parts[0], .value: parts[1], .domain: host, .path: "/"])
        }
        self.init(url: url, options: [AVURLAssetHTTPCookiesKey: cookies])
    }
}

enum Sound {
    /// Films are heard even if the phone is set to silent, as everywhere.
    static func turnOn() {
        try? AVAudioSession.sharedInstance().setCategory(.playback, mode: .moviePlayback)
        try? AVAudioSession.sharedInstance().setActive(true)
    }
}

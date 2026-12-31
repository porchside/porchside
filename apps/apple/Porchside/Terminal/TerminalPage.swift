import PorchsideCore
import SwiftUI

/// A terminal that is open on a device.
@Observable
final class TerminalLine {
    private(set) var ended = ""
    private(set) var isOpen = false
    /// Changes with everything that is new to draw.
    private(set) var version = 0
    /// Held until the next key, as on phones nobody can hold two.
    private(set) var held = Held(shift: false, alt: false, control: false)

    @ObservationIgnored private(set) var core = Terminal(columns: 80, rows: 24)
    @ObservationIgnored private let server: Server
    @ObservationIgnored private let device: Device
    @ObservationIgnored private var live: Live?
    @ObservationIgnored private var work: Task<Void, Never>?
    @ObservationIgnored private var size: (columns: UInt16, rows: UInt16)?

    init(server: Server, device: Device) {
        self.server = server
        self.device = device
    }

    /// The first size opens it.
    func fit(columns: UInt16, rows: UInt16) {
        guard columns > 1, rows > 1, size.map({ $0 != (columns, rows) }) ?? true else { return }
        let isFirst = size == nil
        size = (columns, rows)
        let message = core.resize(columns: columns, rows: rows)
        version += 1
        if isFirst { open() } else { live?.send(message) }
    }

    func open() {
        guard let size else { return }
        close()
        core = Terminal(columns: size.columns, rows: size.rows)
        (ended, isOpen, version) = ("", false, version + 1)
        let address = server.terminalAddress(id: device.id, columns: size.columns, rows: size.rows)
        guard let live = Live(address, headers: server.liveHeaders()) else { return }
        self.live = live
        work = Task { [weak self] in
            await live.follow { news in await self?.hear(news) }
        }
    }

    private func hear(_ news: Live.News) async {
        switch news {
        case .open: isOpen = true
        case let .data(data):
            let answer = core.feed(bytes: data)
            if !answer.isEmpty { live?.send(answer) }
            version += 1
        case .text: break
        case let .closed(wasOpen):
            guard !Task.isCancelled else { return }
            isOpen = false
            ended = wasOpen ? "The terminal was closed." : await server.whyNoTerminal(id: device.id)
        }
    }

    func close() {
        work?.cancel()
        live?.close()
        live = nil
    }

    // What someone types

    private func send(_ data: Data) {
        if !data.isEmpty { live?.send(data) }
    }

    func type(_ text: String, with held: Held? = nil) {
        send(core.typed(text: text, held: held ?? self.held))
        letGo()
    }

    func press(_ key: TerminalKey, with held: Held? = nil) {
        send(core.key(key: key, held: held ?? self.held))
        letGo()
    }

    func paste(_ text: String) { send(core.pasted(text: text)) }

    func scroll(rows: Int32, column: UInt16, row: UInt16) {
        send(core.scroll(rows: rows, column: column, row: row))
        version += 1
    }

    func holdControl() { held = Held(shift: false, alt: held.alt, control: !held.control) }

    func holdAlt() { held = Held(shift: false, alt: !held.alt, control: held.control) }

    private func letGo() {
        if held.control || held.alt { held = Held(shift: false, alt: false, control: false) }
        version += 1
    }
}

struct TerminalPage: View {
    let device: Device
    @Environment(Home.self) private var home
    @Environment(\.dismiss) private var dismiss
    @State private var line: TerminalLine?
    #if os(tvOS)
    @State private var command = ""
    #endif

    var body: some View {
        VStack(spacing: 0) {
            HStack(spacing: Space.gap * 0.6) {
                #if os(iOS)
                Button("Close", systemImage: "xmark") { dismiss() }
                    .labelStyle(.iconOnly)
                    .frame(width: 44, height: 44)
                #endif
                Text(device.name).font(.cardTitle).lineLimit(1)
                Spacer()
                #if os(iOS)
                Button("Paste", systemImage: "doc.on.clipboard") {
                    if let text = UIPasteboard.general.string { line?.paste(text) }
                }
                .labelStyle(.iconOnly)
                .frame(width: 44, height: 44)
                #endif
            }
            .padding(.horizontal, Space.gap * 0.6)
            .padding(.vertical, 2)
            .background(.surface)
            if let line {
                TerminalSurface(line: line, version: line.version, isOpen: line.isOpen)
                    .padding(.horizontal, 8)
                    .padding(.top, 6)
                    .overlay { if !line.ended.isEmpty { ended(line) } else if !line.isOpen { ProgressView() } }
                keys(line)
            } else {
                Spacer()
            }
        }
        .background(Color(number: line?.core.sheet().back ?? 0x0F1715).ignoresSafeArea())
        .environment(\.colorScheme, .dark)
        .foregroundStyle(.ink)
        .onAppear { line = TerminalLine(server: home.server, device: device) }
        .onDisappear { line?.close() }
    }

    private func ended(_ line: TerminalLine) -> some View {
        VStack(spacing: Space.gap) {
            Text(line.ended).multilineTextAlignment(.center)
            Button("Open again") { line.open() }.buttonStyle(.main)
        }
        .padding(Space.gap * 1.5)
        .frame(maxWidth: Space.gap * 24)
        .background(.raised, in: .rect(cornerRadius: Space.round))
    }

    private static let special: [(String, TerminalKey)] = [
        ("Esc", .escape), ("Tab", .tab), ("↑", .up), ("↓", .down), ("←", .left), ("→", .right),
    ]

    private func keys(_ line: TerminalLine) -> some View {
        ScrollView(.horizontal) {
            HStack(spacing: Space.gap * 0.45) {
                #if os(tvOS)
                TextField("Type a command", text: $command)
                    .textInputAutocapitalization(.never)
                    .autocorrectionDisabled()
                    .frame(width: 560)
                    .onSubmit {
                        line.type(command, with: Held(shift: false, alt: false, control: false))
                        line.press(.enter)
                        command = ""
                    }
                    .accessibilityIdentifier("command")
                Button("Ctrl C") { line.type("c", with: Held(shift: false, alt: false, control: true)) }
                #else
                KeyCap("Ctrl", isHeld: line.held.control) { line.holdControl() }
                KeyCap("Alt", isHeld: line.held.alt) { line.holdAlt() }
                #endif
                ForEach(Self.special, id: \.0) { name, key in KeyCap(name) { line.press(key) } }
                #if os(iOS)
                ForEach(["|", "/", "~", "-"], id: \.self) { letter in KeyCap(letter) { line.type(letter) } }
                KeyCap("PgUp") { line.press(.pageUp) }
                KeyCap("PgDn") { line.press(.pageDown) }
                #endif
            }
            .padding(Space.gap * 0.5)
        }
        .scrollIndicators(.hidden)
        .background(.surface)
    }
}

/// A key above the keyboard.
struct KeyCap: View {
    let name: String
    var isHeld = false
    let action: () -> Void

    init(_ name: String, isHeld: Bool = false, action: @escaping () -> Void) {
        self.name = name
        self.isHeld = isHeld
        self.action = action
    }

    var body: some View {
        #if os(tvOS)
        Button(name, action: action)
        #else
        Button(action: action) {
            Text(name)
                .font(.system(.callout, design: .monospaced))
                .frame(minWidth: 44, minHeight: 40)
                .padding(.horizontal, 3)
                .background(isHeld ? .lamp : .hairline, in: .rect(cornerRadius: 9))
                .foregroundStyle(isHeld ? .ground : .ink)
        }
        .buttonStyle(.plain)
        .accessibilityAddTraits(isHeld ? .isSelected : [])
        #endif
    }
}

import PorchsideCore
import SwiftUI

/// Someone else's screen, as if you sat in front of it.
struct ScreenPage: View {
    let device: Device
    @Environment(Home.self) private var home
    @Environment(\.dismiss) private var dismiss
    @State private var line: ScreenLine?
    #if os(tvOS)
    @State private var hasTools = false
    @State private var text = ""
    #endif

    var body: some View {
        VStack(spacing: 0) {
            if let line {
                #if os(iOS)
                bar(line)
                #endif
                ZStack {
                    ScreenSurface(line: line, onRemote: remote)
                        #if os(iOS)
                        .ignoresSafeArea(.container, edges: .horizontal)
                        #else
                        .ignoresSafeArea()
                        .disabled(line.stage != .open || hasTools)
                        #endif
                    status(line)
                }
                #if os(iOS)
                if line.stage == .open { keys(line) }
                #endif
            }
        }
        .frame(maxWidth: .infinity, maxHeight: .infinity)
        .background(Color.black.ignoresSafeArea())
        .environment(\.colorScheme, .dark)
        .foregroundStyle(.ink)
        #if os(iOS)
        .persistentSystemOverlays(.hidden)
        .defersSystemGestures(on: .vertical)
        #else
        .paper(isPresented: $hasTools) { if let line { tools(line) } }
        #endif
        .task {
            let line = ScreenLine(home: home, device: device)
            self.line = line
            await line.look()
        }
        .onChange(of: line?.stage) { _, stage in
            // Nobody touches a phone while they only watch what happens there.
            UIApplication.shared.isIdleTimerDisabled = stage == .open
        }
        .onDisappear {
            UIApplication.shared.isIdleTimerDisabled = false
            line?.leave()
        }
    }

    private func remote() {
        #if os(tvOS)
        hasTools = true
        #endif
    }

    @ViewBuilder
    private func status(_ line: ScreenLine) -> some View {
        switch line.stage {
        case .open: EmptyView()
        case .looking, .opening:
            VStack(spacing: Space.gap) {
                ProgressView()
                Text(line.stage == .looking ? "Looking for the screen" : "Opening the screen of \(device.name)").foregroundStyle(.muted)
            }
        case .ended:
            sheet {
                Text(line.problem)
                Button("Open again") { Task { await line.look() } }.buttonStyle(.main)
            }
        case .asking:
            sheet {
                if line.way != nil { signIn(line) } else { help(line) }
            }
        }
    }

    private func sheet(@ViewBuilder content: () -> some View) -> some View {
        ScrollView {
            VStack(alignment: .leading, spacing: Space.gap) {
                content()
                #if os(tvOS)
                Button("Close") { dismiss() }
                #endif
            }
            .padding(Space.gap * 1.5)
            .frame(maxWidth: Space.gap * 29)
            .background(.surface, in: .rect(cornerRadius: 24))
            .padding(Space.gap)
            .frame(maxWidth: .infinity)
        }
        .defaultScrollAnchor(.center)
        .scrollBounceBehavior(.basedOnSize)
    }

    @ViewBuilder
    private func signIn(_ line: ScreenLine) -> some View {
        @Bindable var line = line
        Text("Sign in to \(device.name)").font(.sectionTitle)
        ProblemText(text: line.problem)
        if let ways = line.ways?.ways, ways.count > 1 {
            Picker("Which screen", selection: $line.way) {
                ForEach(ways, id: \.port) { way in
                    Text(way.kind == "rdp" ? "Remote desktop (RDP)" : "Screen sharing (VNC\(way.port == 5900 ? "" : ", \(way.port)"))").tag(Optional(way))
                }
            }
        }
        if line.way?.needs == .account {
            Text("With the name and password that you use on \(device.name) itself.").foregroundStyle(.muted)
            Field("Name on \(device.name)", text: $line.username).textContentType(.username).accessibilityIdentifier("screen name")
        } else if line.way?.needs == .password {
            Text("With the password that was chosen for sharing the screen of \(device.name).").foregroundStyle(.muted)
        }
        if line.way?.needs != .nothing {
            Field("Password", text: $line.password, isSecret: true)
                .textContentType(.password)
                .onSubmit { line.open() }
                .accessibilityIdentifier("screen password")
            Text("Porchside passes it on and doesn't keep it.").font(.footnote).foregroundStyle(.muted)
        }
        Button("Show the screen") { line.open() }
            .buttonStyle(.main)
            .disabled(line.way?.needs != .nothing && line.password.isEmpty)
    }

    @ViewBuilder
    private func help(_ line: ScreenLine) -> some View {
        if !line.problem.isEmpty {
            ProblemText(text: line.problem)
        } else if line.ways?.blocked == true {
            Text("\(device.name) doesn't pass its screen on").font(.sectionTitle)
            Text("Its SSH server is set up to not pass anything on. Open the file sshd_config on it, change the line with AllowTcpForwarding to “AllowTcpForwarding local”, and restart the SSH server.")
        } else {
            Text("Turn on screen sharing on \(device.name)").font(.sectionTitle)
            switch device.os {
            case "macos":
                Text("On the Mac, open System Settings, General and then Sharing. Turn on Screen Sharing there.")
            case "windows":
                Text("On the PC, open Settings, System and then Remote Desktop, and turn it on.")
                Text("Windows Home doesn't have this. Install a VNC server there instead, such as TightVNC, and let it accept connections from the PC itself.")
            default:
                Text("With GNOME, open Settings, System and then Remote Desktop. With KDE Plasma 6.7 or newer, look for Remote Desktop in System Settings.")
                Text("Anything else works with a VNC server on port 5900, such as x11vnc, wayvnc or TigerVNC.")
            }
            Text("Nothing has to be opened in a firewall, because Porchside goes through SSH.").font(.footnote).foregroundStyle(.muted)
        }
        Button("Look again") { Task { await line.look() } }.buttonStyle(.main)
    }

    private static let special = [
        ("Esc", "Escape"), ("Tab", "Tab"), ("Del", "Delete"), ("↑", "ArrowUp"), ("↓", "ArrowDown"), ("←", "ArrowLeft"), ("→", "ArrowRight"),
    ].map { ($0.0, Key(code: $0.1, key: $0.1)) }

    private func ctrlAltDel(_ line: ScreenLine) {
        line.press(Key(code: "ControlLeft", key: "Control"), Key(code: "AltLeft", key: "Alt"), Key(code: "Delete", key: "Delete"))
    }

    #if os(iOS)
    private func bar(_ line: ScreenLine) -> some View {
        HStack(spacing: 2) {
            Button("Close", systemImage: "xmark") { dismiss() }.frame(width: 44, height: 44)
            Text(device.name).font(.cardTitle).lineLimit(1)
            Spacer()
            if line.stage == .open {
                Menu("More", systemImage: "ellipsis") {
                    Button("Paste", systemImage: "doc.on.clipboard") { line.paste() }
                    if device.os == "windows" { Button("Ctrl Alt Del", systemImage: "lock.open") { ctrlAltDel(line) } }
                }
                .frame(width: 44, height: 44)
                Button("Move the pointer like on a touchpad", systemImage: "cursorarrow.motionlines") { line.toggleTouchpad() }
                    .frame(width: 44, height: 44)
                    .foregroundStyle(line.touchpad ? .lamp : .ink)
                    .accessibilityAddTraits(line.touchpad ? .isSelected : [])
                Button("Keyboard", systemImage: "keyboard") {
                    guard let surface = line.surface else { return }
                    _ = surface.isFirstResponder ? surface.resignFirstResponder() : surface.becomeFirstResponder()
                }
                .frame(width: 44, height: 44)
            }
        }
        .labelStyle(.iconOnly)
        .padding(.horizontal, 6)
        .background(.surface)
    }

    private func keys(_ line: ScreenLine) -> some View {
        ScrollView(.horizontal) {
            HStack(spacing: 6) {
                ForEach(line.holds, id: \.self) { name in KeyCap(name, isHeld: line.held.contains(name)) { line.hold(name) } }
                ForEach(Self.special, id: \.0) { name, key in KeyCap(name) { line.press(key) } }
            }
            .padding(7)
        }
        .scrollIndicators(.hidden)
        .background(.surface)
    }
    #else
    /// What a remote can't do by itself.
    private func tools(_ line: ScreenLine) -> some View {
        Paper(title: device.name) {
            Text("Move the pointer with the remote, and press to click. The play button brings you here.").foregroundStyle(.muted)
            TextField("Type something", text: $text)
                .textInputAutocapitalization(.never)
                .autocorrectionDisabled()
                .onSubmit {
                    line.type(text)
                    text = ""
                }
                .accessibilityIdentifier("typing")
            HStack {
                Button("Enter") { line.press(Key(code: "Enter", key: "Enter")) }
                Button("Backspace") { line.press(Key(code: "Backspace", key: "Backspace")) }
                ForEach(Self.special.prefix(3), id: \.0) { name, key in Button(name) { line.press(key) } }
            }
            HStack {
                ForEach(line.holds, id: \.self) { name in
                    Button(line.held.contains(name) ? "\(name), held" : name) { line.hold(name) }
                }
                if device.os == "windows" { Button("Ctrl Alt Del") { ctrlAltDel(line) } }
            }
            HStack {
                Button("Right click") { act { line.send(line.core.click(button: 4)) } }
                Button("Double click") { act { line.send(line.core.click(button: 1) + line.core.click(button: 1)) } }
                Button("Scroll up") { line.send(line.core.scroll(x: 0, y: -240)) }
                Button("Scroll down") { line.send(line.core.scroll(x: 0, y: 240)) }
            }
            HStack {
                Button("Back to the screen") { hasTools = false }
                Button("Close the screen", role: .destructive) {
                    hasTools = false
                    dismiss()
                }
            }
        }
    }

    private func act(_ work: () -> Void) {
        work()
        hasTools = false
    }
    #endif
}

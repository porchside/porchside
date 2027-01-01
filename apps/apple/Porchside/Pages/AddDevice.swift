import PorchsideCore
import SwiftUI

/// Three steps: where it is, who to sign in as, and what to call it.
struct AddDevice: View {
    @Environment(Home.self) private var home
    @Environment(\.dismiss) private var dismiss
    @State private var step = Step.find
    @State private var network: Network?
    @State private var host = ""
    @State private var port = "22"
    @State private var identity: Identity?
    @State private var username = ""
    @State private var password = ""
    @State private var hasKey = false
    @State private var added: Device?
    @State private var looks = Looks()
    @State private var isJoining = false

    private enum Step {
        case find, signIn, finish
    }

    var body: some View {
        Paper(title: "Add a device") {
            switch step {
            case .find: find
            case .signIn: signIn
            case .finish: finish
            }
        }
        .task { network = try? await home.server.network() }
        .paper(isPresented: $isJoining) { JoinNetwork() }
        .interactiveDismissDisabled(step != .find)
    }

    @ViewBuilder
    private var find: some View {
        Text("Any Mac, Windows or Linux computer with SSH turned on.").foregroundStyle(.muted)
        if let network, network.enabled {
            LazyVGrid(columns: [GridItem(.adaptive(minimum: Space.gap * 11), spacing: Space.gap * 0.7)], spacing: Space.gap * 0.7) {
                ForEach(network.nodes, id: \.address) { node in
                    Button { look(at: node) } label: {
                        VStack(alignment: .leading) {
                            Label(node.name, systemImage: node.online ? "lightbulb.fill" : "lightbulb").font(.cardTitle)
                            Text(node.address).font(.footnote).foregroundStyle(.muted)
                        }
                        .padding(Space.inset)
                        .frame(maxWidth: .infinity, alignment: .leading)
                    }
                    .tileStyle()
                    .disabled(!node.online)
                }
                Button { isJoining = true } label: {
                    Label("Connect a computer", systemImage: "plus")
                        .padding(Space.inset)
                        .frame(maxWidth: .infinity, minHeight: Space.gap * 4)
                }
                .tileStyle()
            }
        }
        Labelled(network?.enabled == true ? "Or type its address" : "Address of the device") {
            HStack {
                Field("100.64.0.5 or studio.local", text: $host)
                    .keyboardType(.URL)
                    .accessibilityIdentifier("host")
                Field("Port", text: $port)
                    .keyboardType(.numberPad)
                    .frame(width: Space.gap * 6)
                    .accessibilityLabel("Port")
            }
        }
        WorkButton("Find it", busy: "Looking for it…") {
            identity = try await home.server.lookAtHost(host: host, port: UInt16(port) ?? 22)
            step = .signIn
        }
        .disabled(host.isEmpty)
        HowToTurnOnSsh()
    }

    private func look(at node: Node) {
        (host, port, looks.name) = (node.address, "22", node.name)
        Task {
            await home.attempt {
                identity = try await home.server.lookAtHost(host: node.address, port: 22)
                step = .signIn
            }
        }
    }

    @ViewBuilder
    private var signIn: some View {
        Text("Found it. Sign in with the name and password you use on that device.")
        if let identity {
            Text("Its identity is \(Text(identity.fingerprint).font(.system(.footnote, design: .monospaced))), and Porchside will refuse to connect if that ever changes.")
                .font(.footnote)
                .foregroundStyle(.muted)
            Field("User name on the device", text: $username).accessibilityIdentifier("username")
            if hasKey {
                Labelled("Add this line to ~/.ssh/authorized_keys on the device") { Command(text: identity.publicKey) }
            } else {
                Field("Password on the device", text: $password, isSecret: true).accessibilityIdentifier("device password")
                Text("Used once to let Porchside in with its own key. It isn't saved.").font(.footnote).foregroundStyle(.muted)
            }
            Toggle("I'd rather add Porchside's key myself", isOn: $hasKey)
            WorkButton("Sign in", busy: "Signing in…") {
                let form = NewDevice(
                    name: looks.name.isEmpty ? host : looks.name, host: host, port: UInt16(port) ?? 22, username: username,
                    fingerprint: identity.fingerprint, password: hasKey ? "" : password
                )
                let device = try await home.server.addDevice(device: form)
                password = ""
                added = device
                looks.icon = device.shape
                looks.name = looks.name.isEmpty ? device.host : looks.name
                step = .finish
                await home.loadDevices()
            }
            .disabled(username.isEmpty || (!hasKey && password.isEmpty))
        }
        Button("Back") { step = .find }.frame(maxWidth: .infinity, minHeight: 44)
    }

    @ViewBuilder
    private var finish: some View {
        Text("It's connected. What should it be called?")
        LooksForm(looks: $looks)
        WorkButton("Save") {
            guard let added else { return }
            try await home.server.editDevice(id: added.id, name: looks.name, icon: looks.icon, group: looks.group)
            await home.loadDevices()
            dismiss()
        }
        .disabled(looks.name.isEmpty)
    }
}

private struct HowToTurnOnSsh: View {
    @State private var isOpen = false

    var body: some View {
        VStack(alignment: .leading, spacing: Space.gap) {
            Button("How do I turn on SSH on that device?") { isOpen.toggle() }.frame(minHeight: 44)
            if isOpen {
                Text("**Mac.** Open System Settings, General, Sharing, and turn on Remote Login.")
                Text("**Windows.** Open PowerShell as an administrator and run:")
                Command(text: "Add-WindowsCapability -Online -Name OpenSSH.Server~~~~0.0.1.0; Set-Service sshd -StartupType Automatic; Start-Service sshd")
                Text("**Ubuntu, Debian and Raspberry Pi.** Run:")
                Command(text: "sudo apt install openssh-server")
                Text("**Fedora and similar.** Run:")
                Command(text: "sudo systemctl enable --now sshd")
            }
        }
    }
}

/// How another computer gets into the private network.
struct JoinNetwork: View {
    @Environment(Home.self) private var home
    @Environment(\.dismiss) private var dismiss
    @State private var system = "Linux"
    @State private var key: NetworkKey?
    @State private var problem = ""

    private var install: String {
        switch system {
        case "Mac": "brew install --cask tailscale-app"
        case "Windows": "winget install Tailscale.Tailscale"
        default: "curl -fsSL https://tailscale.com/install.sh | sh"
        }
    }

    var body: some View {
        Paper(title: "Connect a computer") {
            Text("On the computer you want to add, do these two steps. It then appears here.")
            Picker("Its system", selection: $system) {
                ForEach(["Linux", "Mac", "Windows"], id: \.self) { Text($0) }
            }
            .pickerStyle(.segmented)
            Labelled("1. Install the Tailscale app", hint: "You don't need a Tailscale account.") {
                Command(text: install)
            }
            Labelled(
                "2. Connect it to your network" + (system == "Windows" ? ", in PowerShell as an administrator" : ""),
                hint: "This works for one computer, within the next hour. Don't share it."
            ) {
                if let key {
                    Command(text: "\(system == "Linux" ? "sudo " : "")tailscale up --login-server \(key.address) --auth-key \(key.key)")
                } else {
                    ProblemText(text: problem)
                }
            }
            Button("I've done this") { dismiss() }.buttonStyle(.main)
        }
        .task {
            do { key = try await home.server.networkKey() } catch { problem = home.words(for: error) }
        }
    }
}

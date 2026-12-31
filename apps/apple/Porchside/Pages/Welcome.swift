import PorchsideCore
import SwiftUI

/// Finds the server and signs someone in.
struct Welcome: View {
    @Environment(Door.self) private var door
    @State private var found: Found?

    var body: some View {
        NavigationStack {
            #if os(tvOS)
            HStack(spacing: 90) {
                VStack(alignment: .leading, spacing: 40) {
                    Logo(size: 74)
                    if let found { TvSignIn(found: found) { self.found = nil } } else { FindServer { found = $0 } }
                }
                .frame(maxWidth: found == nil ? 760 : 1400, alignment: .leading)
                if found == nil { Devices().frame(maxWidth: .infinity) }
            }
            .frame(maxWidth: .infinity, maxHeight: .infinity)
            .background(.ground)
            #else
            ScrollView {
                VStack(alignment: .leading, spacing: 26) {
                    Logo(size: 40).padding(.top, 28)
                    Devices().frame(maxHeight: 190)
                    if let found { SignIn(found: found) { self.found = nil } } else { FindServer { found = $0 } }
                }
                .padding(22)
                .frame(maxWidth: 480)
                .frame(maxWidth: .infinity)
            }
            .scrollBounceBehavior(.basedOnSize)
            .background(.ground)
            #endif
        }
    }

    private struct Devices: View {
        var body: some View {
            Grid(horizontalSpacing: Space.gap, verticalSpacing: Space.gap) {
                GridRow {
                    DeviceArt(shape: "server")
                    DeviceArt(shape: "laptop").offset(y: Space.gap)
                }
                GridRow {
                    DeviceArt(shape: "desktop", isOn: false)
                    DeviceArt(shape: "mini").offset(y: Space.gap)
                }
            }
            .padding(Space.gap * 1.6)
            .frame(maxWidth: .infinity)
            .background(.backdrop, in: .rect(cornerRadius: Space.round * 1.3))
        }
    }
}

/// The first step: where is it?
private struct FindServer: View {
    let onFound: (Found) -> Void
    @Environment(Door.self) private var door
    @State private var address = ""
    @State private var problem = ""
    @State private var isLooking = false
    @State private var isScanning = false

    var body: some View {
        VStack(alignment: .leading, spacing: Space.gap) {
            Text("Where is your Porchside?").font(.pageTitle)
            Text("Type the address that you open it with in a browser.").foregroundStyle(.muted)
            Field("home.example.com", text: $address)
                .keyboardType(.URL)
                .textContentType(.URL)
                .submitLabel(.go)
                .onSubmit { find() }
                .accessibilityIdentifier("address")
            ProblemText(text: problem.isEmpty ? door.reason : problem)
            Button(isLooking ? "Looking for it…" : "Find it", action: find)
                .buttonStyle(.main)
                .disabled(isLooking || address.isEmpty)
            #if os(iOS)
            if CodeCamera.isThere {
                Button("Scan a picture instead", systemImage: "qrcode.viewfinder") { isScanning = true }
                    .frame(maxWidth: .infinity, minHeight: 44)
                Text("It's in Porchside on another screen, under Settings, Phones and TVs.")
                    .font(.footnote)
                    .foregroundStyle(.muted)
            }
            #endif
        }
        .onAppear { if address.isEmpty { address = door.lastAddress } }
        #if os(iOS)
        .sheet(isPresented: $isScanning) {
            CodeCamera { text in
                guard let invitation = readInvitation(link: text) else { return false }
                isScanning = false
                door.invitation = invitation
                return true
            }
        }
        #endif
    }

    private func find() {
        guard !isLooking, !address.isEmpty else { return }
        isLooking = true
        problem = ""
        door.reason = ""
        Task {
            do {
                onFound(try await findServer(typed: address, http: Connection.shared))
            } catch {
                problem = error.words
            }
            isLooking = false
        }
    }
}

/// The second step, with a name and a password.
struct SignIn: View {
    let found: Found
    let onBack: () -> Void
    @Environment(Door.self) private var door
    @State private var code = ""
    @State private var name = ""
    @State private var password = ""
    @State private var problem = ""
    @State private var isBusy = false
    @State private var isSure = false

    private var isNew: Bool { found.status.setupNeeded }
    private var isExposed: Bool { PorchsideCore.isExposed(address: found.address) }

    var body: some View {
        VStack(alignment: .leading, spacing: Space.gap) {
            Text(isNew ? "Make this place yours" : "Welcome back").font(.pageTitle)
            Button(action: onBack) {
                Label(found.address, systemImage: "chevron.left").lineLimit(1).font(.callout)
            }
            .accessibilityHint("Goes back to the address")
            if isNew {
                Text("Create the first account. It can add devices and invite other people.").foregroundStyle(.muted)
                Field("Setup code", text: $code)
                Text("It's at the end of the link in the server's log.").font(.footnote).foregroundStyle(.muted)
            }
            Field("Name", text: $name)
                .textContentType(.username)
                .accessibilityIdentifier("name")
            Field("Password", text: $password, isSecret: true)
                .textContentType(isNew ? .newPassword : .password)
                .onSubmit { enter() }
                .accessibilityIdentifier("password")
            if isNew {
                Text("At least 10 characters. A few words in a row work well.").font(.footnote).foregroundStyle(.muted)
            }
            if isExposed {
                Toggle(isOn: $isSure) {
                    Text("This address isn't protected, so others on the way could read your password. Send it anyway.")
                        .font(.footnote)
                }
                .accessibilityIdentifier("sure")
            }
            ProblemText(text: problem)
            Button(isNew ? "Create account" : "Sign in", action: enter)
                .buttonStyle(.main)
                .disabled(isBusy || name.isEmpty || password.isEmpty || (isExposed && !isSure))
        }
    }

    private func enter() {
        guard !isBusy, !(isExposed && !isSure) else { return }
        isBusy = true
        problem = ""
        let server = Server(address: found.address, session: nil, http: Connection.shared)
        let device = Door.deviceName
        Task {
            do {
                let user = isNew
                    ? try await server.setUp(code: code, name: name, password: password, device: device)
                    : try await server.signIn(name: name, password: password, device: device)
                door.enter(server, as: user)
            } catch {
                problem = error.words
                // Nobody can see what is wrong with it, so it is typed anew.
                if !isNew, case .Refused = error as? Problem { password = "" }
            }
            isBusy = false
        }
    }
}

#if os(tvOS)
/// The second step on a TV, where typing a password is no fun.
private struct TvSignIn: View {
    let found: Found
    let onBack: () -> Void
    @Environment(Door.self) private var door
    @State private var code: Code?
    @State private var problem = ""
    @State private var round = 0
    @State private var isSure = false

    var body: some View {
        HStack(alignment: .center, spacing: 80) {
            VStack(alignment: .leading, spacing: 30) {
                Text("Sign in with your phone").font(.pageTitle)
                if needsWarning {
                    Text("This address isn't protected, so others on the way could take over the sign-in and read what you do.")
                    Button("Go on anyway") {
                        isSure = true
                        round += 1
                    }
                } else if let code {
                    Text("Point its camera at the picture. Or open Porchside anywhere, then Settings, Phones and TVs, Add a TV, and type this code:")
                        .foregroundStyle(.muted)
                    Text(code.code)
                        .font(.system(size: 76, weight: .semibold, design: .monospaced))
                        .accessibilityIdentifier("code")
                } else if problem.isEmpty {
                    ProgressView()
                }
                ProblemText(text: problem)
                if !problem.isEmpty { Button("Try again") { round += 1 } }
                NavigationLink("Use a password instead") {
                    ScrollView {
                        SignIn(found: found, onBack: onBack).frame(maxWidth: 800).padding(40)
                    }
                }
                Button("Another address", action: onBack)
            }
            .frame(width: 800, alignment: .leading)
            if let code { Squares(rows: code.squares).frame(width: 520) }
        }
        .task(id: round) { if !needsWarning { await wait() } }
    }

    private var needsWarning: Bool { !isSure && isExposed(address: found.address) }

    /// Shows a code, and a new one when it is too old.
    private func wait() async {
        problem = ""
        let server = Server(address: found.address, session: nil, http: Connection.shared)
        do {
            while !Task.isCancelled {
                let asked = try await server.askForCode(name: "Apple TV")
                code = asked
                let end = Date.now + Double(asked.seconds) - 5
                while Date.now < end, !Task.isCancelled {
                    try await Task.sleep(for: .seconds(2))
                    if let user = try await server.finishCode(secret: asked.secret) {
                        return door.enter(server, as: user)
                    }
                }
            }
        } catch is CancellationError {
        } catch {
            code = nil
            problem = error.words
        }
    }
}
#endif

/// Something to type into, which looks the same everywhere.
struct Field: View {
    let title: String
    @Binding var text: String
    var isSecret = false

    init(_ title: String, text: Binding<String>, isSecret: Bool = false) {
        self.title = title
        _text = text
        self.isSecret = isSecret
    }

    var body: some View {
        Group {
            if isSecret { SecureField(title, text: $text) } else { TextField(title, text: $text) }
        }
        .textInputAutocapitalization(.never)
        .autocorrectionDisabled()
        #if os(iOS)
        .padding(.horizontal, 15)
        .frame(minHeight: 50)
        .background(.raised, in: .rect(cornerRadius: 13))
        .overlay { RoundedRectangle(cornerRadius: 13).strokeBorder(.hairline) }
        #endif
    }
}

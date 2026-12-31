import PorchsideCore
import SwiftUI

struct SettingsPage: View {
    @Environment(Home.self) private var home
    @State private var network: Network?

    enum Part: Hashable {
        case you, places, people, libraries, network, assistant, licences
    }

    private var parts: [(part: Part, name: String, icon: String)] {
        var parts: [(Part, String, String)] = [
            (.you, "You", "person.crop.circle"),
            (.places, "Phones and TVs", "ipad.and.iphone"),
        ]
        if home.user.isAdmin {
            parts += [(.people, "People", "person.2"), (.libraries, "Movies", "film.stack")]
            if network?.enabled == true { parts.append((.network, "Network", "network")) }
        }
        return parts + [(.assistant, "AI assistant", "sparkles")]
    }

    var body: some View {
        ScrollView {
            VStack(alignment: .leading, spacing: Space.gap) {
                #if os(tvOS)
                Text("Settings").font(.pageTitle)
                #endif
                LazyVGrid(columns: [GridItem(.adaptive(minimum: Space.gap * 11), spacing: Space.gap)], spacing: Space.gap) {
                    ForEach(parts, id: \.part) { part, name, icon in
                        NavigationLink(value: part) {
                            VStack(alignment: .leading, spacing: Space.gap) {
                                Image(systemName: icon)
                                    .font(.system(size: Space.gap * 1.8, weight: .light))
                                    .foregroundStyle(.leaf)
                                    .frame(height: Space.gap * 2.3)
                                Text(name).font(.cardTitle)
                            }
                            .padding(Space.inset * 1.2)
                            .frame(maxWidth: .infinity, alignment: .leading)
                            .contentShape(.rect)
                        }
                        .tileStyle()
                        .accessibilityIdentifier("settings \(name)")
                    }
                }
                Text("\(home.user.name) at \(home.server.address())").foregroundStyle(.muted).padding(.top, Space.gap)
                Text("Porchside \(home.version)").font(.footnote).foregroundStyle(.muted)
                NavigationLink("What it is made with", value: Part.licences)
                    .frame(minHeight: 44)
                    .accessibilityIdentifier("licences")
            }
            .padding(.horizontal, Space.gap)
            .padding(.bottom, Space.gap * 4)
        }
        .background(.ground)
        #if os(iOS)
        .navigationTitle("Settings")
        #endif
        .navigationDestination(for: Part.self) { part in
            switch part {
            case .you: You()
            case .places: Places()
            case .people: People()
            case .libraries: Libraries()
            case .network: NetworkPart(network: $network)
            case .assistant: Assistant()
            case .licences: Licences()
            }
        }
        .task { if home.user.isAdmin { network = try? await home.server.network() } }
    }
}

/// A page of the settings: a few words, a button and a grid of cards.
struct PartPage<Actions: View, Content: View>: View {
    let title: String
    let text: String
    let load: () async throws -> Void
    @ViewBuilder let actions: Actions
    @ViewBuilder let content: Content
    @Environment(Home.self) private var home

    var body: some View {
        ScrollView {
            VStack(alignment: .leading, spacing: Space.gap) {
                #if os(tvOS)
                Text(title).font(.pageTitle)
                #endif
                if !text.isEmpty { Text(text).foregroundStyle(.muted) }
                actions
                LazyVGrid(columns: [GridItem(.adaptive(minimum: Space.gap * 20), spacing: Space.gap)], spacing: Space.gap) { content }
            }
            .padding(.horizontal, Space.gap)
            .padding(.bottom, Space.gap * 4)
        }
        .background(.ground)
        #if os(iOS)
        .navigationTitle(title)
        .navigationBarTitleDisplayMode(.inline)
        .refreshable { await home.attempt(load) }
        #endif
        .task { await home.attempt(load) }
    }
}

/// Something in the settings, and what can be done with it.
struct PartCard<Actions: View>: View {
    let name: String
    let about: String
    var mark: String?
    @ViewBuilder let actions: Actions

    var body: some View {
        HStack(spacing: Space.gap) {
            if let mark {
                Text(mark)
                    .font(.sectionTitle)
                    .foregroundStyle(.leaf)
                    .frame(width: Space.gap * 3, height: Space.gap * 3)
                    .background(.softLeaf, in: .circle)
                    .accessibilityHidden(true)
            }
            VStack(alignment: .leading, spacing: 2) {
                Text(name).font(.cardTitle)
                if !about.isEmpty { Text(about).font(.footnote).foregroundStyle(.muted) }
            }
            .frame(maxWidth: .infinity, alignment: .leading)
            actions
        }
        .padding(Space.inset)
        .frame(minHeight: Space.gap * 4.6)
        .card()
    }
}

/// Removes something, after asking.
struct RemoveButton: View {
    let name: String
    let question: String
    let text: String
    var action = "Remove"
    let work: () async throws -> Void
    @Environment(Home.self) private var home
    @State private var isAsking = false

    var body: some View {
        Button(name, systemImage: "trash") { isAsking = true }
            .labelStyle(.iconOnly)
            .frame(minWidth: 44, minHeight: 44)
            .confirmationDialog(question, isPresented: $isAsking, titleVisibility: .visible) {
                Button(action, role: .destructive) { Task { await home.attempt(work) } }
            } message: {
                Text(text)
            }
    }
}

func date(_ seconds: Int64) -> String {
    Date(timeIntervalSince1970: Double(seconds)).formatted(date: .abbreviated, time: .omitted)
}

private struct You: View {
    @Environment(Home.self) private var home
    @AppStorage("appearance") private var appearance = Appearance.automatic
    @State private var current = ""
    @State private var next = ""
    @State private var isReplacing = false

    var body: some View {
        PartPage(title: "You", text: "", load: {}) {
        } content: {
            box("Appearance") {
                Picker("Appearance", selection: $appearance) {
                    ForEach(Appearance.allCases, id: \.self) { Text($0.name) }
                }
                .pickerStyle(.segmented)
                .labelsHidden()
            }
            box("Change your password") {
                Field("Current password", text: $current, isSecret: true).textContentType(.password)
                Field("New password", text: $next, isSecret: true).textContentType(.newPassword)
                Text("At least 10 characters. Your other browsers are signed out, and your assistants are disconnected.")
                    .font(.footnote)
                    .foregroundStyle(.muted)
                WorkButton("Change password") {
                    try await home.server.changePassword(current: current, next: next)
                    (current, next) = ("", "")
                    home.say("Your password was changed")
                }
                .disabled(current.isEmpty || next.isEmpty)
            }
            if home.user.isAdmin {
                box("Porchside's key") {
                    Text("Porchside signs in to every device with its own key, which is also in your backups. If someone else may have seen a backup, replace it.")
                        .foregroundStyle(.muted)
                    Button("Replace the key", systemImage: "key") { isReplacing = true }.frame(minHeight: 44)
                }
            }
            box("Porchside \(home.version)") {
                Text("\(home.user.name) at \(home.server.address())").foregroundStyle(.muted)
                Button("Sign out", systemImage: "rectangle.portrait.and.arrow.right") { Task { await home.signOut() } }
                    .frame(minHeight: 44)
                    .accessibilityIdentifier("sign out")
            }
        }
        .confirmationDialog("Replace Porchside's key?", isPresented: $isReplacing, titleVisibility: .visible) {
            Button("Replace it", role: .destructive) { replace() }
        } message: {
            Text("Every device has to be on. Each gets the new key, and the old one stops working everywhere.")
        }
    }

    private func box(_ title: String, @ViewBuilder content: () -> some View) -> some View {
        VStack(alignment: .leading, spacing: Space.gap) {
            Text(title).font(.sectionTitle)
            content()
            Spacer(minLength: 0)
        }
        .padding(Space.inset * 1.4)
        .frame(maxWidth: .infinity, maxHeight: .infinity, alignment: .topLeading)
        .card()
    }

    private func replace() {
        Task {
            await home.attempt {
                let left = try await home.server.replaceKey().oldKeyLeftOn
                if left.isEmpty {
                    home.say("Every device has the new key")
                } else {
                    home.say("The new key works, but the old one couldn't be removed from \(left.joined(separator: ", ")).", isBad: true)
                }
            }
        }
    }
}

private struct People: View {
    @Environment(Home.self) private var home
    @State private var people: [User] = []
    @State private var isAdding = false
    @State private var name = ""
    @State private var password = ""
    @State private var isAdmin = false

    var body: some View {
        PartPage(title: "People", text: "Each person has their own account. Choose what they can use from a device's page.", load: load) {
            Button("Add someone", systemImage: "plus") {
                (name, password, isAdmin) = ("", "", false)
                isAdding = true
            }
            .buttonStyle(.main)
        } content: {
            ForEach(people, id: \.id) { one in
                let isMe = one.id == home.user.id
                PartCard(name: one.name, about: (one.isAdmin ? "Admin" : "Member") + (isMe ? ", you" : ""), mark: String(one.name.prefix(1)).uppercased()) {
                    if !isMe {
                        RemoveButton(
                            name: "Remove \(one.name)", question: "Remove \(one.name)?",
                            text: "They are signed out everywhere and lose their access and watching history."
                        ) {
                            try await home.server.removePerson(id: one.id)
                            try await load()
                        }
                    }
                }
            }
        }
        .sheet(isPresented: $isAdding) {
            Paper(title: "Add someone") {
                Labelled("Name") { Field("Name", text: $name).accessibilityIdentifier("person name") }
                Labelled("First password", hint: "At least 10 characters. Tell them, and they can change it in Settings.") {
                    Field("First password", text: $password).accessibilityIdentifier("first password")
                }
                Toggle("Admin: can use every device and change everything", isOn: $isAdmin)
                WorkButton("Add") {
                    _ = try await home.server.addPerson(name: name, password: password, isAdmin: isAdmin)
                    isAdding = false
                    try await load()
                }
                .disabled(name.isEmpty || password.isEmpty)
            }
        }
    }

    private func load() async throws { people = try await home.server.people() }
}

private struct NetworkPart: View {
    @Binding var network: Network?
    @Environment(Home.self) private var home
    @State private var isJoining = false

    var body: some View {
        PartPage(title: "Network", text: "Computers and phones on your private network at \(network?.address ?? "").", load: load) {
            Button("Connect a computer", systemImage: "plus") { isJoining = true }.buttonStyle(.main)
        } content: {
            ForEach(network?.nodes ?? [], id: \.address) { node in
                PartCard(name: node.name, about: node.address) {
                    Label(node.online ? "On" : "Off", systemImage: node.online ? "lightbulb.fill" : "lightbulb")
                        .font(.footnote)
                        .foregroundStyle(node.online ? .lamp : .muted)
                }
            }
        }
        .sheet(isPresented: $isJoining, onDismiss: { Task { await home.attempt(load) } }) { JoinNetwork() }
    }

    private func load() async throws { network = try await home.server.network() }
}

private struct Assistant: View {
    @Environment(Home.self) private var home
    @State private var tokens: [Token] = []
    @State private var isAdding = false
    @State private var name = ""
    @State private var token = ""

    private var address: String { home.server.address() + "/mcp" }

    var body: some View {
        PartPage(
            title: "AI assistant",
            text: "Lets an assistant such as Claude look at your devices, files and movies. It can only read, and only what you can open yourself. What it reads is sent to the company that runs the assistant.",
            load: load
        ) {
            Button("Connect one", systemImage: "plus") {
                (name, token) = ("", "")
                isAdding = true
            }
            .buttonStyle(.main)
        } content: {
            ForEach(tokens, id: \.id) { one in
                PartCard(name: one.name, about: one.usedAt.map { "Last used \(date($0))" } ?? "Not used yet") {
                    RemoveButton(name: "Remove \(one.name)", question: "Disconnect \(one.name)?", text: "It can't use Porchside any more.") {
                        try await home.server.removeToken(id: one.id)
                        try await load()
                    }
                }
            }
        }
        .sheet(isPresented: $isAdding, onDismiss: { token = "" }) {
            Paper(title: "Connect an assistant") {
                if token.isEmpty {
                    Labelled("Name") { Field("Such as Claude on my laptop", text: $name) }
                    WorkButton("Create a token") {
                        token = try await home.server.addToken(name: name)
                        try await load()
                    }
                    .disabled(name.isEmpty)
                } else {
                    Text("Copy this now. The token is only shown once.")
                    Labelled("For Claude Code") {
                        Command(text: "claude mcp add --transport http porchside \(address) --header \"Authorization: Bearer \(token)\"")
                    }
                    Labelled("For other apps, the address") { Command(text: address) }
                    Labelled("And the token") { Command(text: token) }
                    Button("Done") { isAdding = false }.buttonStyle(.main)
                }
            }
        }
    }

    private func load() async throws { tokens = try await home.server.tokens() }
}

/// What others made, with the licences that say it may be used here.
private struct Licences: View {
    @State private var parts: [String] = []

    var body: some View {
        ScrollView {
            LazyVStack(alignment: .leading, spacing: Space.gap * 2) {
                #if os(tvOS)
                Text("What it is made with").font(.pageTitle)
                #endif
                ForEach(parts.indices, id: \.self) { part in
                    // The names come first, and then the licence that they share.
                    let halves = parts[part].split(separator: "\n\n", maxSplits: 1)
                    VStack(alignment: .leading, spacing: Space.gap * 0.7) {
                        Text(halves[0]).font(.callout.weight(.semibold))
                        if halves.count > 1 { Text(halves[1]).font(.system(.footnote, design: .monospaced)).foregroundStyle(.muted) }
                    }
                    .frame(maxWidth: .infinity, alignment: .leading)
                    #if os(tvOS)
                    .focusable()
                    #endif
                }
            }
            .padding(Space.gap)
        }
        .background(.ground)
        #if os(iOS)
        .navigationTitle("What it is made with")
        .navigationBarTitleDisplayMode(.inline)
        #endif
        .task {
            guard let file = Bundle.main.url(forResource: "licences", withExtension: "txt") else { return }
            parts = ((try? String(contentsOf: file, encoding: .utf8)) ?? "").components(separatedBy: "\u{0C}")
        }
    }
}

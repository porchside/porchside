import PorchsideCore
import SwiftUI

#if os(tvOS)
private let tileWidth: CGFloat = 380
#else
private let tileWidth: CGFloat = 154
#endif

struct DevicePage: View {
    let id: Int64
    @Environment(Home.self) private var home
    @Environment(\.dismiss) private var dismiss
    @State private var sheet: Sheet?
    @State private var isRemoving = false

    private enum Sheet: Identifiable {
        case edit, people

        var id: Self { self }
    }

    var body: some View {
        ScrollView {
            if let device = home.device(id) {
                VStack(spacing: Space.gap) {
                    hero(device)
                    LazyVGrid(columns: [GridItem(.adaptive(minimum: tileWidth), spacing: Space.gap)], spacing: Space.gap) {
                        ForEach(device.uses(in: home)) { use in
                            Button { use.open(device, in: home) } label: { tile(use, device) }
                                .tileStyle()
                                .accessibilityIdentifier("use \(use.name)")
                        }
                    }
                    #if os(tvOS)
                    if home.user.isAdmin { HStack { actions(device) } }
                    #endif
                }
                .padding(.horizontal, Space.gap)
                .padding(.bottom, Space.gap * 4)
            } else {
                Nothing(title: "This device isn't here any more", text: "Someone removed it, or stopped sharing it with you.")
            }
        }
        .background(.ground)
        #if os(iOS)
        .navigationTitle(home.device(id)?.name ?? "Device")
        .navigationBarTitleDisplayMode(.inline)
        .toolbar {
            if home.user.isAdmin, let device = home.device(id) {
                Menu("More", systemImage: "ellipsis") { actions(device) }
            }
        }
        #endif
        .sheet(item: $sheet) { sheet in
            if let device = home.device(id) {
                switch sheet {
                case .edit: EditDevice(device: device)
                case .people: DevicePeople(device: device)
                }
            }
        }
        .confirmationDialog("Remove \(home.device(id)?.name ?? "it")?", isPresented: $isRemoving, titleVisibility: .visible) {
            Button("Remove", role: .destructive) { remove() }
        } message: {
            Text("Its movies and everyone's access disappear from Porchside, and Porchside can't sign in to it any more. Your files on it stay.")
        }
    }

    private func hero(_ device: Device) -> some View {
        #if os(tvOS)
        HStack(spacing: Space.gap * 1.2) {
            DeviceArt(shape: device.shape, isOn: device.online)
                .frame(width: 440)
                .padding([.horizontal, .top], Space.gap * 0.7)
                .background(.backdrop)
            VStack(alignment: .leading, spacing: 4) {
                Text(device.name).font(.pageTitle)
                Text("\(device.system). \(device.username) at \(device.host)").foregroundStyle(.muted)
            }
            Spacer(minLength: 0)
        }
        .card(round: 24)
        #else
        VStack(alignment: .leading, spacing: 0) {
            DeviceArt(shape: device.shape, isOn: device.online)
                .frame(maxHeight: Space.gap * 13)
                .padding([.horizontal, .top], Space.gap)
                .frame(maxWidth: .infinity)
                .background(.backdrop)
            VStack(alignment: .leading, spacing: 4) {
                Text(device.name).font(.pageTitle)
                Text("\(device.system). \(device.username) at \(device.host)").foregroundStyle(.muted)
            }
            .padding(Space.inset * 1.4)
        }
        .card(round: 24)
        #endif
    }

    private func tile(_ use: Use, _ device: Device) -> some View {
        VStack(alignment: .leading, spacing: 3) {
            Image(systemName: use.icon)
                .font(.system(size: Space.gap * 1.9, weight: .light))
                .foregroundStyle(.leaf)
                .frame(height: Space.gap * 2.4)
                .padding(.bottom, Space.gap * 0.6)
            Text(use.name).font(.cardTitle)
            Text(words(for: use, device)).font(.footnote).foregroundStyle(.muted).multilineTextAlignment(.leading)
            Spacer(minLength: 0)
        }
        .padding(Space.inset * 1.2)
        .frame(maxWidth: .infinity, maxHeight: .infinity, alignment: .topLeading)
    }

    private func words(for use: Use, _ device: Device) -> String {
        switch use {
        case .files: device.takesFiles ? "Open, send, copy and move" : "Open and download"
        case .screen: "As if you sat in front of it"
        case .terminal: "Run commands"
        case .movies: "\(home.films(on: device)) on this device"
        }
    }

    @ViewBuilder
    private func actions(_ device: Device) -> some View {
        Button("Edit", systemImage: "pencil") { sheet = .edit }
        Button("Who can use it", systemImage: "person.2") { sheet = .people }
        Button("Remove", systemImage: "trash", role: .destructive) { isRemoving = true }
    }

    private func remove() {
        Task {
            await home.attempt {
                let isForgotten = try await home.server.removeDevice(id: id)
                if !isForgotten {
                    home.say("It's removed here. It was off, so it still knows Porchside's key.")
                }
                dismiss()
                await home.loadDevices()
                await home.loadFilms()
            }
        }
    }
}

extension View {
    /// A large button with a card's look.
    @ViewBuilder
    func tileStyle() -> some View {
        #if os(tvOS)
        buttonStyle(.card)
        #else
        buttonStyle(.whole).card()
        #endif
    }
}

/// What a device is called and looks like.
private struct EditDevice: View {
    let device: Device
    @Environment(Home.self) private var home
    @Environment(\.dismiss) private var dismiss
    @State private var looks = Looks()

    var body: some View {
        Paper(title: "Edit \(device.name)") {
            LooksForm(looks: $looks)
            WorkButton("Save") {
                try await home.server.editDevice(id: device.id, name: looks.name, icon: looks.icon, group: looks.group)
                await home.loadDevices()
                dismiss()
            }
            .disabled(looks.name.isEmpty)
        }
        .onAppear { looks = Looks(name: device.name, icon: device.shape, group: device.group) }
    }
}

struct Looks {
    var name = ""
    var icon = "server"
    var group = ""
}

struct LooksForm: View {
    @Binding var looks: Looks

    var body: some View {
        Labelled("Name") { Field("Name", text: $looks.name).accessibilityIdentifier("device name") }
        Labelled("Looks like") {
            LazyVGrid(columns: [GridItem(.adaptive(minimum: Space.gap * 6), spacing: Space.gap * 0.6)], spacing: Space.gap * 0.6) {
                ForEach(deviceShapes(), id: \.self) { shape in
                    let isChosen = looks.icon == shape
                    Button { looks.icon = shape } label: {
                        VStack(spacing: 2) {
                            DeviceArt(shape: shape, isOn: isChosen)
                            Text(shapeName(shape: shape)).font(.caption)
                        }
                        .padding(Space.inset * 0.6)
                        .background(isChosen ? .softLeaf : .clear, in: .rect(cornerRadius: Space.round * 0.7))
                        .overlay {
                            RoundedRectangle(cornerRadius: Space.round * 0.7)
                                .strokeBorder(isChosen ? .leaf : .hairline, lineWidth: isChosen ? 2 : 1)
                        }
                    }
                    #if os(tvOS)
                    .buttonStyle(.card)
                    #else
                    .buttonStyle(.whole)
                    #endif
                    .accessibilityAddTraits(isChosen ? .isSelected : [])
                }
            }
        }
        Labelled("Group", hint: "Leave it empty if you don't need groups.") { Field("Such as Home or Work", text: $looks.group) }
    }
}

/// What everyone may do on a device.
private struct DevicePeople: View {
    let device: Device
    @Environment(Home.self) private var home
    @State private var people: [PersonAccess]?
    @State private var problem = ""
    @State private var last: Task<Void, Never>?
    @State private var unsent = 0
    @State private var isWrong = false

    var body: some View {
        Paper(title: "Who can use \(device.name)") {
            Text("Admins can always use every device.").foregroundStyle(.muted)
            ProblemText(text: problem)
            if let people {
                ForEach(people, id: \.person.id) { one in
                    PersonCard(device: device, person: one.person, access: one.access) { change(one.person, to: $0) }
                }
                if people.isEmpty { Text("There's nobody else yet. Add people in Settings.") }
            } else if problem.isEmpty {
                ProgressView().frame(maxWidth: .infinity)
            }
        }
        .task { await load() }
    }

    private func load() async {
        do { people = try await home.server.deviceAccess(id: device.id) } catch { (people, problem) = (nil, home.words(for: error)) }
    }

    /// Sends one change after the other. If one didn't work, what is true is
    /// shown again after the last one.
    private func change(_ person: User, to access: Access) {
        guard let place = people?.firstIndex(where: { $0.person.id == person.id }) else { return }
        people?[place] = PersonAccess(person: person, access: access)
        unsent += 1
        let before = last
        last = Task {
            await before?.value
            if await !home.attempt({ try await home.server.setDeviceAccess(id: device.id, person: person.id, access: access) }) { isWrong = true }
            unsent -= 1
            if unsent == 0, isWrong {
                isWrong = false
                await load()
            }
        }
    }
}

private struct PersonCard: View {
    let device: Device
    let person: User
    let access: Access
    let onChange: (Access) -> Void
    @State private var folder = ""

    var body: some View {
        VStack(alignment: .leading, spacing: Space.gap) {
            Text(person.name).font(.sectionTitle)
            Picker("Files", selection: Binding { access.files } set: { onChange(access.with(files: $0)) }) {
                Text("No access").tag(FileAccess.nothing)
                Text("Open and download").tag(FileAccess.read)
                Text("Also send, change and delete").tag(FileAccess.write)
            }
            if access.files != .nothing {
                Labelled("Only inside this folder") {
                    Field("Every folder", text: $folder)
                        .onSubmit { onChange(access.with(folder: folder)) }
                        .submitLabel(.done)
                }
            }
            Toggle("Can use the terminal", isOn: Binding { access.terminal } set: { onChange(access.with(terminal: $0)) })
            Toggle("Can use the screen", isOn: Binding { access.screen } set: { onChange(access.with(screen: $0)) })
            if !warning.isEmpty { Text(warning).font(.footnote).foregroundStyle(.muted) }
        }
        .padding(Space.inset * 1.2)
        .card()
        .onAppear { folder = access.folder }
        .onChange(of: access.folder) { folder = access.folder }
        .onDisappear { if folder != access.folder { onChange(access.with(folder: folder)) } }
    }

    private var warning: String {
        if access.terminal {
            "With the terminal, \(person.name) can reach everything \(device.username) can on this device, including files outside the folder above."
        } else if access.screen {
            "With the screen, \(person.name) can do everything that the account they sign in with can, including with files outside the folder above."
        } else if access.files == .write {
            (access.folder.isEmpty ? "Someone who can change every file can also change how the device works. " : "")
                + "Choose a folder that only has what you share. A home folder has hidden files that decide who can sign in to the device."
        } else {
            ""
        }
    }
}

extension Access {
    func with(files: FileAccess? = nil, terminal: Bool? = nil, screen: Bool? = nil, folder: String? = nil) -> Access {
        Access(
            files: files ?? self.files, terminal: terminal ?? self.terminal,
            screen: screen ?? self.screen, folder: folder ?? self.folder
        )
    }
}

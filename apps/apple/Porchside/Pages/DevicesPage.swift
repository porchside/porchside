import PorchsideCore
import SwiftUI

struct DevicesPage: View {
    @Environment(Home.self) private var home
    @State private var words = ""
    @State private var isAdding = false

    #if os(tvOS)
    private let columns = [GridItem(.adaptive(minimum: 400), spacing: Space.gap)]
    #else
    @Environment(\.horizontalSizeClass) private var width
    private var columns: [GridItem] {
        [GridItem(.adaptive(minimum: width == .regular ? 220 : 150), spacing: Space.gap)]
    }
    #endif

    private struct Group: Identifiable {
        let id: String
        let devices: [Device]
    }

    private var groups: [Group] {
        let shown = (home.devices ?? []).filter { words.isEmpty || titleMatches(title: "\($0.name) \($0.group)", words: words) }
        return Dictionary(grouping: shown, by: \.group)
            .map { Group(id: $0.key, devices: $0.value) }
            .sorted { $1.id.isEmpty || (!$0.id.isEmpty && $0.id.localizedCompare($1.id) == .orderedAscending) }
    }

    var body: some View {
        ScrollView {
            VStack(alignment: .leading, spacing: Space.gap * 1.7) {
                #if os(tvOS)
                HStack {
                    Logo(size: 60)
                    Spacer()
                    if home.user.isAdmin { Button("Add a device", systemImage: "plus") { isAdding = true } }
                }
                #endif
                ProblemText(text: home.problem)
                if let devices = home.devices {
                    if devices.isEmpty { empty } else { grid }
                } else if home.problem.isEmpty {
                    ProgressView().frame(maxWidth: .infinity, minHeight: 200)
                }
            }
            .padding(.horizontal, Space.gap)
            .padding(.bottom, Space.gap * 4)
        }
        .background(.ground)
        #if os(iOS)
        .navigationTitle("Devices")
        .refreshable { await home.loadDevices() }
        .toolbar {
            if home.user.isAdmin {
                Button("Add a device", systemImage: "plus") { isAdding = true }
            }
        }
        .searchable(if: (home.devices?.count ?? 0) > 8, text: $words, prompt: "Find a device")
        #endif
        .sheet(isPresented: $isAdding) { AddDevice() }
    }

    @ViewBuilder
    private var grid: some View {
        ForEach(groups) { group in
            VStack(alignment: .leading, spacing: Space.gap) {
                if groups.count > 1 || !group.id.isEmpty {
                    Text(group.id.isEmpty ? "Other devices" : group.id).font(.sectionTitle).accessibilityAddTraits(.isHeader)
                }
                LazyVGrid(columns: columns, spacing: Space.gap) {
                    ForEach(group.devices, id: \.id) { DeviceCard(device: $0) }
                }
            }
        }
        if groups.isEmpty { Text("Nothing matches “\(words)”.").foregroundStyle(.muted) }
    }

    private var empty: some View {
        Nothing(
            title: "No devices yet",
            text: home.user.isAdmin
                ? "Add any Mac, Windows or Linux computer with SSH turned on."
                : "Nobody has shared a device with you yet. Ask the person who set this up."
        ) {
            if home.user.isAdmin { Button("Add a device") { isAdding = true }.buttonStyle(.main) }
        }
    }
}

private struct DeviceCard: View {
    let device: Device
    @Environment(Home.self) private var home

    var body: some View {
        #if os(tvOS)
        Button { home.path.append(.device(device.id)) } label: { picture }
            .buttonStyle(.card)
            .contextMenu { ForEach(device.uses(in: home)) { use in Button(use.name, systemImage: use.icon) { use.open(device, in: home) } } }
            .accessibilityIdentifier("device \(device.name)")
        #else
        VStack(spacing: 0) {
            NavigationLink(value: Route.device(device.id)) { picture }
                .buttonStyle(.plain)
                .accessibilityIdentifier("device \(device.name)")
            let uses = device.uses(in: home)
            if !uses.isEmpty {
                Divider().overlay(.hairline)
                HStack(spacing: 0) {
                    ForEach(uses) { use in
                        Button { use.open(device, in: home) } label: {
                            Image(systemName: use.icon)
                                .font(.system(size: 17, weight: .medium))
                                .foregroundStyle(.leaf)
                                .frame(maxWidth: .infinity, minHeight: 46)
                                .contentShape(.rect)
                        }
                        .buttonStyle(.plain)
                        .accessibilityLabel("\(use.name) on \(device.name)")
                    }
                }
            }
        }
        .card(round: 22)
        #endif
    }

    private var picture: some View {
        VStack(alignment: .leading, spacing: 0) {
            DeviceArt(shape: device.shape, isOn: device.online)
                .padding(.horizontal, Space.gap)
                .padding(.top, Space.gap * 0.7)
                .frame(maxWidth: .infinity)
                .background(.backdrop)
            VStack(alignment: .leading, spacing: 2) {
                Text(device.name)
                    .font(.cardTitle)
                    .foregroundStyle(device.online ? .ink : .muted)
                    .lineLimit(2)
                Text(device.system).font(.footnote).foregroundStyle(.muted)
            }
            .padding(Space.inset)
            Spacer(minLength: 0)
        }
        .frame(maxHeight: .infinity)
        #if os(tvOS)
        .background(.surface)
        #endif
        .contentShape(.rect)
        .accessibilityElement(children: .combine)
    }
}

/// What someone can do on a device.
enum Use: Identifiable {
    case files, screen, terminal, movies

    var id: Self { self }

    var name: String {
        switch self {
        case .files: "Files"
        case .screen: "Screen"
        case .terminal: "Terminal"
        case .movies: "Movies"
        }
    }

    var icon: String {
        switch self {
        case .files: "folder"
        case .screen: "display"
        case .terminal: "apple.terminal"
        case .movies: "film"
        }
    }

    func open(_ device: Device, in home: Home) {
        switch self {
        case .files: home.path.append(.files(device: device.id, path: ""))
        case .screen: home.showing = .screen(device)
        case .terminal: home.showing = .terminal(device)
        case .movies: home.room = .movies
        }
    }
}

extension Device {
    func uses(in home: Home) -> [Use] {
        var uses: [Use] = []
        if access.files != .nothing { uses.append(.files) }
        if access.screen { uses.append(.screen) }
        if access.terminal { uses.append(.terminal) }
        if home.films(on: self) > 0 { uses.append(.movies) }
        return uses
    }
}

#if os(iOS)
extension View {
    /// Only asks for words if there is a lot to look through.
    @ViewBuilder
    func searchable(if isNeeded: Bool, text: Binding<String>, prompt: String) -> some View {
        if isNeeded { searchable(text: text, prompt: prompt) } else { self }
    }
}
#endif

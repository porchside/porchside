import PorchsideCore
import SwiftUI

/// The folders that movies come from.
struct Libraries: View {
    @Environment(Home.self) private var home
    @State private var libraries: [MediaLibrary] = []
    @State private var scanning: Int64?
    @State private var sharing: MediaLibrary?
    @State private var isAdding = false

    var body: some View {
        PartPage(title: "Movies", text: "Folders with movies or shows, on any device. Only you can see a new one until you share it.", load: load) {
            if home.devices?.isEmpty == false {
                Button("Add a folder", systemImage: "plus") { isAdding = true }.buttonStyle(.main)
            } else {
                Text("Add a device first, then choose a folder on it.")
            }
        } content: {
            ForEach(libraries, id: \.id, content: card)
        }
        .paper(isPresented: $isAdding) { AddLibrary { try await load() } }
        .paper(item: $sharing) { ShareLibrary(library: $0) }
    }

    private func card(_ library: MediaLibrary) -> some View {
        VStack(alignment: .leading, spacing: Space.gap) {
            VStack(alignment: .leading, spacing: 2) {
                Text(library.name).font(.cardTitle)
                Text("\(library.items) \(library.kind == .shows ? "episodes" : "movies") on \(library.device)").font(.footnote).foregroundStyle(.muted)
                Text(library.path).font(.system(.footnote, design: .monospaced)).foregroundStyle(.muted)
            }
            HStack {
                Button(scanning == library.id ? "Scanning…" : "Scan", systemImage: "arrow.clockwise") { scan(library) }
                    .disabled(scanning != nil)
                Button("Share", systemImage: "person.2") { sharing = library }
                Spacer()
                RemoveButton(
                    name: "Remove \(library.name)", question: "Remove \(library.name)?",
                    text: "It disappears from Movies for everyone. The files on the device aren't touched."
                ) {
                    try await home.server.removeLibrary(id: library.id)
                    try await load()
                    await home.loadFilms()
                }
            }
            #if os(iOS)
            .buttonStyle(.bordered)
            #endif
        }
        .padding(Space.inset * 1.2)
        .frame(maxWidth: .infinity, alignment: .leading)
        .card()
    }

    private func load() async throws { libraries = try await home.server.libraries() }

    private func scan(_ library: MediaLibrary) {
        scanning = library.id
        Task {
            await home.attempt {
                let found = try await home.server.scanLibrary(id: library.id)
                home.say("\(library.name): \(found) found")
                try await load()
                await home.loadFilms()
            }
            scanning = nil
        }
    }
}

extension MediaLibrary: @retroactive Identifiable {}

private struct AddLibrary: View {
    let onAdded: () async throws -> Void
    @Environment(Home.self) private var home
    @Environment(\.dismiss) private var dismiss
    @State private var device: Int64?
    @State private var kind = LibraryKind.movies
    @State private var path = ""
    @State private var name = ""

    var body: some View {
        Paper(title: "Add a folder") {
            Labelled("Device") {
                LazyVGrid(columns: [GridItem(.adaptive(minimum: Space.gap * 9), spacing: Space.gap * 0.7)], spacing: Space.gap * 0.7) {
                    ForEach(home.devices ?? [], id: \.id) { one in
                        Button { device = one.id } label: {
                            VStack {
                                DeviceArt(shape: one.shape, isOn: one.online).frame(maxHeight: Space.gap * 6)
                                Text(one.name).font(.cardTitle).lineLimit(1)
                            }
                            .padding(Space.inset * 0.7)
                            .frame(maxWidth: .infinity)
                            .background(device == one.id ? .softLeaf : .clear)
                        }
                        .tileStyle()
                        .disabled(!one.online)
                        .accessibilityIdentifier("on \(one.name)")
                    }
                }
            }
            Labelled("What's in it") {
                Picker("What's in it", selection: $kind) {
                    Text("Movies").tag(LibraryKind.movies)
                    Text("Shows").tag(LibraryKind.shows)
                }
                .pickerStyle(.segmented)
                .labelsHidden()
            }
            if let device {
                FolderPicker(device: device, path: $path).id(device)
                Labelled("Name") { Field("The folder's own name", text: $name) }
                WorkButton("Add this folder", busy: "Looking for movies…") {
                    let added = try await home.server.addLibrary(device: device, path: path, name: name, kind: kind)
                    home.say("\(added.items) found in \(added.name)")
                    try await onAdded()
                    await home.loadFilms()
                    dismiss()
                }
                .disabled(path.isEmpty)
            }
        }
        .onChange(of: device) { path = "" }
    }
}

private struct ShareLibrary: View {
    let library: MediaLibrary
    @Environment(Home.self) private var home
    @Environment(\.dismiss) private var dismiss
    @State private var people: [User] = []
    @State private var everyone = false
    @State private var chosen: Set<Int64> = []
    @State private var isKnown = false

    var body: some View {
        Paper(title: "Share \(library.name)") {
            Text("People can watch what's in it. They can't see or change the device's other files.").foregroundStyle(.muted)
            Toggle("Everyone with an account", isOn: $everyone)
            if !everyone {
                ForEach(people, id: \.id) { one in
                    Toggle(one.name, isOn: Binding { chosen.contains(one.id) } set: { isOn in
                        if isOn { chosen.insert(one.id) } else { chosen.remove(one.id) }
                    })
                }
            }
            WorkButton("Save") {
                try await home.server.shareLibrary(id: library.id, sharing: Sharing(everyone: everyone, people: Array(chosen)))
                home.say("Saved")
                dismiss()
            }
            // Before that, it would take the library away from everyone.
            .disabled(!isKnown)
        }
        .task {
            await home.attempt {
                let now = try await home.server.librarySharing(id: library.id)
                people = try await home.server.people().filter { $0.id != home.user.id }
                (everyone, chosen, isKnown) = (now.everyone, Set(now.people), true)
            }
        }
    }
}

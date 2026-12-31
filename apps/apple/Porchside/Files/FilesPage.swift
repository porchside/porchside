import PorchsideCore
import SwiftUI
#if os(iOS)
import PhotosUI
import QuickLook
#endif

/// One folder of a device.
struct FilesPage: View {
    let device: Int64
    let path: String
    @Environment(Home.self) private var home
    @AppStorage("files-view") private var look = Look.grid
    @State private var listing: Listing?
    @State private var problem = ""
    @State private var words = ""
    @State private var chosen: Set<String> = []
    @State private var isChoosing = false
    @State private var sheet: Sheet?
    @State private var deleting: [Entry] = []
    @State private var isDeleting = false
    @State private var viewing: Viewing?
    #if os(iOS)
    @State private var opened: URL?
    @State private var sharing: Shared?
    @State private var fetching: Fetching?
    @State private var isPicking = false
    @State private var isPickingPhotos = false
    @State private var photos: [PhotosPickerItem] = []
    #endif

    enum Look: String {
        case grid, list
    }

    private enum Sheet: Identifiable {
        case folder
        case rename(Entry)
        case send([Entry])
        case move([Entry])

        var id: String {
            switch self {
            case .folder: "folder"
            case let .rename(entry): "rename \(entry.name)"
            case .send: "send"
            case .move: "move"
            }
        }
    }

    private var name: String { home.device(device)?.name ?? "this device" }
    private var title: String { path.isEmpty ? name : nameOfPath(path: path) }
    private var canWrite: Bool { listing?.writable == true }
    private var picked: [Entry] { (listing?.entries ?? []).filter { chosen.contains($0.name) } }

    private var shown: [Entry] {
        (listing?.entries ?? []).filter { words.isEmpty || titleMatches(title: $0.name, words: words) }
    }

    private func full(_ entry: Entry) -> String {
        joinPath(folder: listing?.path ?? path, name: entry.name)
    }

    #if os(tvOS)
    private let tileWidth = Space.gap * 7.4
    #else
    @Environment(\.horizontalSizeClass) private var width
    private var tileWidth: CGFloat { width == .regular ? 140 : 104 }
    #endif

    var body: some View {
        ScrollView {
            VStack(alignment: .leading, spacing: Space.gap) {
                #if os(tvOS)
                header
                #endif
                ProblemText(text: problem)
                if listing == nil, problem.isEmpty {
                    ProgressView().frame(maxWidth: .infinity, minHeight: 200)
                } else if listing?.entries.isEmpty == true {
                    ContentUnavailableView("This folder is empty", systemImage: "folder", description: canWrite ? Text(hint) : nil)
                } else if look == .grid {
                    LazyVGrid(columns: [GridItem(.adaptive(minimum: tileWidth), spacing: Space.gap * 0.7)], spacing: Space.gap * 0.7) {
                        ForEach(shown, id: \.name) { tile($0, look: .grid) }
                    }
                } else {
                    LazyVStack(spacing: 0) {
                        ForEach(shown, id: \.name) { tile($0, look: .list) }
                    }
                }
            }
            .padding(.horizontal, Space.gap)
            .padding(.bottom, Space.gap * 6)
        }
        .background(.ground)
        .task(id: path) { await load() }
        .paper(item: $sheet, content: form)
        .confirmationDialog(question, isPresented: $isDeleting, titleVisibility: .visible) {
            Button("Delete", role: .destructive) { delete(deleting) }
        } message: {
            Text("This deletes \(deleting.contains(where: \.folder) ? "everything inside as well, and " : "")straight away. It doesn't go to the device's recycle bin.")
        }
        .fullScreenCover(item: $viewing) { Viewer(what: $0) }
        #if os(iOS)
        .navigationTitle(title)
        .navigationBarTitleDisplayMode(.inline)
        .toolbar { tools }
        .toolbarTitleMenu { folders }
        .searchable(if: (listing?.entries.count ?? 0) > 20, text: $words, prompt: "Find in this folder")
        .refreshable { await load() }
        .safeAreaInset(edge: .bottom) { if isChoosing { bar } }
        .overlay { if let fetching { FetchingView(fetching: fetching) } }
        .onDisappear { fetching?.task?.cancel() }
        .quickLookPreview($opened)
        .sheet(item: $sharing) { ShareSheet(files: [$0.file]) }
        .fileImporter(isPresented: $isPicking, allowedContentTypes: [.item, .folder], allowsMultipleSelection: true) { result in
            if case let .success(files) = result { send(files) }
        }
        .photosPicker(isPresented: $isPickingPhotos, selection: $photos)
        .onChange(of: photos) { sendPhotos() }
        .dropDestination(for: URL.self) { files, _ in
            guard canWrite else { return false }
            send(files)
            return true
        }
        #endif
    }

    // What is there

    private func load() async {
        do {
            listing = try await home.server.files(device: device, path: path)
            problem = ""
            chosen.formIntersection(listing?.entries.map(\.name) ?? [])
        } catch {
            listing = nil
            problem = home.words(for: error)
        }
    }

    private func tile(_ entry: Entry, look: Look) -> some View {
        Button { open(entry) } label: {
            FileTile(entry: entry, look: look, address: address(of: entry), isChosen: isChoosing ? chosen.contains(entry.name) : nil)
        }
        #if os(tvOS)
        .buttonStyle(.card)
        #else
        .buttonStyle(.whole)
        #endif
        .contextMenu { actions([entry]) }
        .accessibilityIdentifier("file \(entry.name)")
    }

    /// Where a small picture of it is, if there is one.
    private func address(of entry: Entry) -> String? {
        guard fileKind(name: entry.name, folder: entry.folder) == .image, entry.size < 6_000_000 else { return nil }
        return home.server.downloadAddress(device: device, path: full(entry), show: true)
    }

    private func open(_ entry: Entry) {
        if isChoosing {
            chosen.formSymmetricDifference([entry.name])
            return
        }
        if entry.folder {
            home.path.append(.files(device: device, path: full(entry)))
            return
        }
        let kind = fileKind(name: entry.name, folder: false)
        let address = home.server.downloadAddress(device: device, path: full(entry), show: true)
        #if os(iOS)
        if kind == .video || kind == .audio {
            viewing = Viewing(name: entry.name, address: address, kind: kind)
        } else {
            fetch([entry]) { opened = $0 }
        }
        #else
        viewing = Viewing(name: entry.name, address: address, kind: kind)
        #endif
    }

    // What can be done with it

    @ViewBuilder
    private func actions(_ entries: [Entry]) -> some View {
        #if os(iOS)
        Button("Download", systemImage: "square.and.arrow.down") { fetch(entries) { sharing = Shared(file: $0) } }
        #endif
        Button("Send to a device", systemImage: "paperplane") { sheet = .send(entries) }
        if canWrite {
            Button("Move", systemImage: "folder") { sheet = .move(entries) }
            if entries.count == 1 { Button("Rename", systemImage: "pencil") { sheet = .rename(entries[0]) } }
            Button("Delete", systemImage: "trash", role: .destructive) {
                deleting = entries
                isDeleting = true
            }
        }
    }

    private var question: String {
        "Delete \(deleting.count == 1 ? deleting[0].name : "\(deleting.count) items")?"
    }

    @ViewBuilder
    private func form(_ sheet: Sheet) -> some View {
        switch sheet {
        case .folder:
            NameForm(title: "New folder", action: "Create folder", name: "") { name in
                try await home.server.newFolder(device: device, path: joinPath(folder: listing?.path ?? path, name: name))
                await load()
            }
        case let .rename(entry):
            NameForm(title: "Rename \(entry.name)", action: "Rename", name: entry.name) { name in
                try await home.server.moveFile(device: device, from: full(entry), to: joinPath(folder: listing?.path ?? path, name: name))
                finish()
            }
        case let .send(entries):
            PlaceForm(title: "Send \(count(entries))", device: nil) { other, folder in
                try await home.transfers.copy(from: device, paths: entries.map(full), to: other, folder: folder)
                home.say("On its way to \(nameOfPath(path: folder))")
                finish()
            }
        case let .move(entries):
            PlaceForm(title: "Move \(count(entries))", device: device) { _, folder in
                for entry in entries {
                    try await home.server.moveFile(device: device, from: full(entry), to: joinPath(folder: folder, name: entry.name))
                }
                finish()
            }
        }
    }

    private func count(_ entries: [Entry]) -> String {
        entries.count == 1 ? entries[0].name : "\(entries.count) items"
    }

    private func finish() {
        isChoosing = false
        chosen = []
        Task { await load() }
    }

    private func delete(_ entries: [Entry]) {
        Task {
            await home.attempt {
                for entry in entries {
                    try await home.server.deleteFile(device: device, path: full(entry))
                }
            }
            finish()
        }
    }

    #if os(tvOS)
    private let hint = "Send something here from another device."

    private var header: some View {
        HStack {
            Text(title).font(.pageTitle)
            Spacer()
            if let parent = listing?.parent {
                Button("Up", systemImage: "arrow.up") { home.path.append(.files(device: device, path: parent)) }
            }
            Button(look == .grid ? "List" : "Grid", systemImage: look == .grid ? "list.bullet" : "square.grid.2x2") {
                look = look == .grid ? .list : .grid
            }
            if canWrite { Button("New folder", systemImage: "folder.badge.plus") { sheet = .folder } }
        }
    }
    #else
    private let hint = "Send files here with the button at the top."

    @ToolbarContentBuilder
    private var tools: some ToolbarContent {
        ToolbarItemGroup(placement: .primaryAction) {
            if isChoosing {
                Button("Done") {
                    isChoosing = false
                    chosen = []
                }
            } else {
                if canWrite {
                    Menu("Add", systemImage: "plus") {
                        Button("Send photos", systemImage: "photo.on.rectangle") { isPickingPhotos = true }
                        Button("Send files", systemImage: "doc") { isPicking = true }
                        Button("New folder", systemImage: "folder.badge.plus") { sheet = .folder }
                    }
                }
                Menu("More", systemImage: "ellipsis") {
                    Button("Select", systemImage: "checkmark.circle") { isChoosing = true }
                    Picker("View", selection: $look) {
                        Label("Grid", systemImage: "square.grid.2x2").tag(Look.grid)
                        Label("List", systemImage: "list.bullet").tag(Look.list)
                    }
                    Button("Transfers", systemImage: "arrow.left.arrow.right") { home.transfers.isOpen = true }
                }
            }
        }
    }

    /// The folders above this one.
    @ViewBuilder
    private var folders: some View {
        let parts = (listing?.path ?? "").split(separator: "/")
        ForEach(Array(parts.indices.dropLast().reversed()), id: \.self) { place in
            Button(String(parts[place]), systemImage: "folder") {
                home.path.append(.files(device: device, path: "/" + parts[...place].joined(separator: "/")))
            }
        }
        if listing?.parent != nil {
            Button("All of \(name)", systemImage: "internaldrive") { home.path.append(.files(device: device, path: "/")) }
        }
    }

    /// What to do with everything that is selected.
    private var bar: some View {
        HStack(spacing: 4) {
            Text(picked.isEmpty ? "Choose something" : "\(picked.count) selected").fontWeight(.semibold)
            Spacer()
            if !picked.isEmpty {
                actions(picked).labelStyle(.iconOnly).frame(minWidth: 40, minHeight: 44)
            }
        }
        .padding(.horizontal, 18)
        .padding(.vertical, 6)
        .background(.raised, in: .capsule)
        .shadow(color: .black.opacity(0.18), radius: 14, y: 5)
        .padding(.horizontal, 12)
        .padding(.bottom, 8)
    }

    private func send(_ files: [URL], areTemporary: Bool = false) {
        guard let here = home.device(device), let folder = listing?.path else { return }
        home.transfers.send(files, to: here, folder: folder, areTemporary: areTemporary)
        Task {
            // Shows them once they have arrived.
            while !home.transfers.active.isEmpty, !Task.isCancelled { try? await Task.sleep(for: .seconds(1)) }
            await load()
        }
    }

    private func sendPhotos() {
        let chosen = photos
        guard !chosen.isEmpty else { return }
        photos = []
        Task {
            var files: [URL] = []
            for item in chosen {
                if let photo = try? await item.loadTransferable(type: PickedPhoto.self) { files.append(photo.file) }
            }
            if files.count < chosen.count { home.say("Some of them couldn't be read.", isBad: true) }
            send(files, areTemporary: true)
        }
    }

    /// Gets files from the device. More than one arrive as a ZIP file.
    private func fetch(_ entries: [Entry], then use: @escaping (URL) -> Void) {
        let isSingle = entries.count == 1 && !entries[0].folder
        let address = isSingle
            ? home.server.downloadAddress(device: device, path: full(entries[0]), show: false)
            : home.server.archiveAddress(device: device, folder: listing?.path ?? path, names: entries.map(\.name))
        let name = isSingle ? entries[0].name : "\(entries.count == 1 ? entries[0].name : title).zip"
        let now = Fetching(name: name, total: isSingle ? entries[0].size : 0)
        fetching?.task?.cancel()
        fetching = now
        now.task = Task {
            await home.attempt { use(try await now.run(address, server: home.server)) }
            if fetching === now { fetching = nil }
        }
    }
    #endif
}

/// How a file or folder looks.
private struct FileTile: View {
    let entry: Entry
    let look: FilesPage.Look
    let address: String?
    /// Nothing if nobody is choosing.
    let isChosen: Bool?

    var body: some View {
        Group {
            if look == .grid {
                VStack(alignment: .leading, spacing: 4) {
                    picture(size: Space.gap * 11)
                        .frame(maxWidth: .infinity)
                        .aspectRatio(4 / 3, contentMode: .fit)
                        .background(.backdrop)
                        .clipShape(.rect(cornerRadius: Space.round * 0.7))
                        .overlay(alignment: .topTrailing) { mark.padding(6) }
                    Text(entry.name).font(.callout.weight(.medium)).lineLimit(2).multilineTextAlignment(.leading)
                    if !entry.folder { Text(formatSize(bytes: entry.size)).font(.footnote).foregroundStyle(.muted) }
                    Spacer(minLength: 0)
                }
                .padding(Space.inset * 0.5)
                .frame(maxHeight: .infinity)
            } else {
                HStack(spacing: Space.gap) {
                    picture(size: Space.gap * 3).frame(width: Space.gap * 2.8, height: Space.gap * 2.8).clipShape(.rect(cornerRadius: 6))
                    VStack(alignment: .leading, spacing: 1) {
                        Text(entry.name).lineLimit(1)
                        Text(about).font(.footnote).foregroundStyle(.muted)
                    }
                    Spacer()
                    mark
                }
                .padding(.vertical, Space.inset * 0.5)
                .padding(.horizontal, Space.inset * 0.5)
                .overlay(alignment: .bottom) { Rectangle().fill(.hairline).frame(height: 1) }
            }
        }
        .background(isChosen == true ? .softLeaf : .clear, in: .rect(cornerRadius: Space.round * 0.8))
        .opacity(entry.name.hasPrefix(".") ? 0.6 : 1)
        .accessibilityElement(children: .combine)
        .accessibilityAddTraits(isChosen == true ? .isSelected : [])
    }

    private var about: String {
        let date = Date(timeIntervalSince1970: Double(entry.modified)).formatted(date: .abbreviated, time: .omitted)
        return entry.folder ? date : "\(formatSize(bytes: entry.size)), \(date)"
    }

    @ViewBuilder
    private var mark: some View {
        if let isChosen {
            Image(systemName: isChosen ? "checkmark.circle.fill" : "circle")
                .font(.title3)
                .foregroundStyle(isChosen ? .leaf : .muted)
                .background(.raised, in: .circle)
        }
    }

    private func picture(size: CGFloat) -> some View {
        // The clear colour takes the space, so that large pictures don't.
        Color.clear.overlay {
            if let address {
                Photo(address: address, size: size) { _ in icon(size) }
            } else {
                icon(size)
            }
        }
        .clipped()
    }

    private func icon(_ size: CGFloat) -> some View {
        let kind = fileKind(name: entry.name, folder: entry.folder)
        return Image(systemName: kind.icon)
            .font(.system(size: size * (look == .grid ? 0.28 : 0.55), weight: .light))
            .foregroundStyle(kind == .folder ? .leaf : [.image, .video, .audio].contains(kind) ? .lamp : .muted)
    }
}

extension FileKind {
    var icon: String {
        switch self {
        case .folder: "folder.fill"
        case .image: "photo"
        case .video: "film"
        case .audio: "music.note"
        case .text: "doc.text"
        case .archive: "doc.zipper"
        case .other: "doc"
        }
    }
}

/// For a new folder, and for a new name.
private struct NameForm: View {
    let title: String
    let action: String
    @State var name: String
    let work: (String) async throws -> Void
    @Environment(\.dismiss) private var dismiss
    @FocusState private var isFocused: Bool

    var body: some View {
        Paper(title: title) {
            Field("Name", text: $name).focused($isFocused).accessibilityIdentifier("file name")
            WorkButton(action) {
                try await work(name)
                dismiss()
            }
            .disabled(name.isEmpty || name.contains("/"))
        }
        .onAppear { isFocused = true }
        #if os(iOS)
        .presentationDetents([.medium])
        #endif
    }
}

/// Chooses a device, unless it is known, and a folder there.
private struct PlaceForm: View {
    let title: String
    let device: Int64?
    let work: (Int64, String) async throws -> Void
    @Environment(Home.self) private var home
    @Environment(\.dismiss) private var dismiss
    @State private var to: Int64?
    @State private var folder = ""

    var body: some View {
        Paper(title: title) {
            if device == nil {
                LazyVGrid(columns: [GridItem(.adaptive(minimum: Space.gap * 9), spacing: Space.gap * 0.7)], spacing: Space.gap * 0.7) {
                    ForEach((home.devices ?? []).filter(\.takesFiles), id: \.id) { one in
                        Button { to = one.id } label: {
                            VStack {
                                DeviceArt(shape: one.shape, isOn: one.online).frame(maxHeight: Space.gap * 6)
                                Text(one.name).font(.cardTitle).lineLimit(1)
                            }
                            .padding(Space.inset * 0.7)
                            .frame(maxWidth: .infinity)
                            .background(to == one.id ? .softLeaf : .clear)
                        }
                        .tileStyle()
                        .disabled(!one.online)
                        .accessibilityIdentifier("to \(one.name)")
                    }
                }
            }
            if let to = device ?? to {
                FolderPicker(device: to, path: $folder).id(to)
                WorkButton(folder.isEmpty ? "Choose a folder" : "To \(nameOfPath(path: folder))") {
                    try await work(to, folder)
                    dismiss()
                }
                .disabled(folder.isEmpty)
            }
        }
        // The folder was one of the device before.
        .onChange(of: to) { folder = "" }
    }
}

/// Goes through the folders of a device. The path is always the open one.
struct FolderPicker: View {
    let device: Int64
    @Binding var path: String
    @Environment(Home.self) private var home
    @State private var listing: Listing?
    @State private var problem = ""
    @State private var opening: Task<Void, Never>?

    var body: some View {
        VStack(alignment: .leading, spacing: Space.gap * 0.7) {
            Text(path.isEmpty ? "Opening…" : path).font(.system(.footnote, design: .monospaced)).foregroundStyle(.muted)
            ProblemText(text: problem)
            LazyVGrid(columns: [GridItem(.adaptive(minimum: Space.gap * 10), spacing: Space.gap * 0.6)], spacing: Space.gap * 0.6) {
                if let parent = listing?.parent {
                    Button { open(parent) } label: { row("Up one folder", "arrow.turn.left.up") }.tileStyle()
                }
                ForEach((listing?.entries ?? []).filter { $0.folder && !$0.name.hasPrefix(".") }, id: \.name) { entry in
                    Button { open(joinPath(folder: path, name: entry.name)) } label: { row(entry.name, "folder.fill") }
                        .tileStyle()
                        .accessibilityIdentifier("folder \(entry.name)")
                }
            }
        }
        .task { open("") }
        .onDisappear { opening?.cancel() }
    }

    private func row(_ name: String, _ icon: String) -> some View {
        Label(name, systemImage: icon)
            .lineLimit(1)
            .padding(Space.inset * 0.8)
            .frame(maxWidth: .infinity, alignment: .leading)
    }

    private func open(_ to: String) {
        opening?.cancel()
        opening = Task {
            do {
                let found = try await home.server.files(device: device, path: to)
                // Another folder or device may have been chosen since.
                guard !Task.isCancelled else { return }
                (listing, path, problem) = (found, found.path, "")
            } catch {
                if !Task.isCancelled { problem = home.words(for: error) }
            }
        }
    }
}

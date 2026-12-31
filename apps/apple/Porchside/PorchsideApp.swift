import PorchsideCore
import SwiftUI

@main
struct PorchsideApp: App {
    @State private var door = Door()
    @AppStorage("appearance") private var appearance = Appearance.automatic

    var body: some Scene {
        WindowGroup {
            Group {
                if let home = door.home {
                    Rooms()
                        .environment(home)
                        .id(ObjectIdentifier(home))
                } else {
                    Welcome()
                }
            }
            .environment(door)
            .accent(.leaf)
            .foregroundStyle(.ink)
            .preferredColorScheme(appearance.scheme)
            .onOpenURL { door.open($0) }
            .alert("Sign in?", isPresented: $door.invitation.isThere, presenting: door.invitation) { invitation in
                Button("Sign in") { Task { await door.accept(invitation) } }
                Button("Cancel", role: .cancel) {}
            } message: { invitation in
                Text("This app then uses the Porchside at \(invitation.address)." + (
                    isExposed(address: invitation.address) ? " That address isn't protected, so others on the way can read what you do." : ""
                ))
            }
        }
    }
}

enum Appearance: String, CaseIterable {
    case automatic, light, dark

    var name: String { rawValue.capitalized }

    var scheme: ColorScheme? {
        switch self {
        case .automatic: nil
        case .light: .light
        case .dark: .dark
        }
    }
}

nonisolated extension Optional {
    /// For alerts and sheets, which want to know whether to show.
    var isThere: Bool {
        get { self != nil }
        set { if !newValue { self = nil } }
    }
}

/// The three parts of the app.
struct Rooms: View {
    @Environment(Home.self) private var home
    @Environment(\.scenePhase) private var phase

    var body: some View {
        @Bindable var home = home
        TabView(selection: $home.room) {
            Tab("Devices", systemImage: "house", value: .devices) {
                NavigationStack(path: $home.path) {
                    DevicesPage().navigationDestination(for: Route.self, destination: page)
                }
            }
            Tab("Movies", systemImage: "film", value: .movies) {
                NavigationStack {
                    MoviesPage().navigationDestination(for: Route.self, destination: page)
                }
            }
            Tab("Settings", systemImage: "gearshape", value: .settings) {
                NavigationStack {
                    SettingsPage()
                }
            }
        }
        #if os(iOS)
        .tabViewStyle(.sidebarAdaptable)
        .overlay(alignment: .bottom) { TransferPill().padding(.bottom, 64) }
        #endif
        .overlay(alignment: .top) { NoteView() }
        .fullScreenCover(item: $home.showing) { showing in
            switch showing {
            case let .film(id): PlayerPage(id: id)
            case let .screen(device): ScreenPage(device: device)
            case let .terminal(device): TerminalPage(device: device)
            }
        }
        .task(id: phase) {
            guard phase == .active else { return }
            await home.greet()
            await home.loadFilms()
            // So that the lamps show which devices are on right now.
            while !Task.isCancelled {
                await home.loadDevices()
                try? await Task.sleep(for: .seconds(15))
            }
        }
    }

    @ViewBuilder
    private func page(_ route: Route) -> some View {
        switch route {
        case let .device(id): DevicePage(id: id)
        case let .files(device, path): FilesPage(device: device, path: path)
        case let .show(title): ShowPage(title: title)
        }
    }
}

/// Something that happened, for a few seconds.
private struct NoteView: View {
    @Environment(Home.self) private var home

    var body: some View {
        Group {
            if let note = home.note {
                Label(note.text, systemImage: note.isBad ? "exclamationmark.triangle" : "checkmark.circle")
                    .font(.callout.weight(.medium))
                    .foregroundStyle(note.isBad ? .danger : .ink)
                    .padding(.horizontal, Space.inset * 1.4)
                    .padding(.vertical, Space.inset)
                    .background(note.isBad ? .softDanger : .raised, in: .rect(cornerRadius: Space.round))
                    .shadow(color: .black.opacity(0.18), radius: 16, y: 6)
                    .padding(Space.gap)
                    .transition(.move(edge: .top).combined(with: .opacity))
                    .accessibilityIdentifier("note")
                    .task(id: note.id) {
                        AccessibilityNotification.Announcement(note.text).post()
                        try? await Task.sleep(for: .seconds(note.isBad ? 7 : 3.5))
                        if !Task.isCancelled { home.forget(note) }
                    }
                    .onTapGesture { home.forget(note) }
            }
        }
        .animation(.spring(duration: 0.35), value: home.note)
    }
}

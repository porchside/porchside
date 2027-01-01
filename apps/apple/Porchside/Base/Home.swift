import PorchsideCore
import SwiftUI

/// Where someone is signed in, and what the pages have in common.
@Observable
final class Home {
    let server: Server
    private(set) var user: User
    private(set) var version = ""
    private(set) var devices: [Device]?
    private(set) var shelf: Shelf?
    private(set) var problem = ""

    var room = Room.devices
    var path: [Route] = []
    /// What fills the whole screen until it is closed.
    var showing: Showing?
    private(set) var note: Note?
    @ObservationIgnored private(set) lazy var transfers = Transfers(home: self)

    @ObservationIgnored private unowned let door: Door

    enum Room: Hashable {
        case devices, movies, settings
    }

    enum Showing: Identifiable, Hashable {
        case film(Int64)
        case screen(Device)
        case terminal(Device)

        var id: Self { self }
    }

    struct Note: Equatable {
        let id = UUID()
        let text: String
        let isBad: Bool
    }

    init(server: Server, user: User, door: Door) {
        self.server = server
        self.user = user
        self.door = door
    }

    // Loading

    /// Whether the sign-in still works, and what the server is.
    func greet() async {
        guard let status = try? await server.status() else { return }
        version = status.version
        if let now = status.user { user = now } else { door.leave(self, because: "Sign in again to go on.") }
    }

    func loadDevices() async {
        do {
            devices = try await server.devices()
            problem = ""
        } catch {
            problem = words(for: error)
        }
    }

    func loadFilms() async {
        do {
            shelf = shelve(items: try await server.media())
            problem = ""
        } catch {
            problem = words(for: error)
        }
    }

    func device(_ id: Int64) -> Device? {
        devices?.first { $0.id == id }
    }

    /// How many films and shows are on a device.
    func films(on device: Device) -> Int {
        guard let shelf else { return 0 }
        let isHere = { (title: Title) in title.copies.contains { $0.deviceId == device.id } }
        return shelf.films.count(where: isHere) + shelf.shows.count { $0.seasons.contains { $0.episodes.contains(where: isHere) } }
    }

    // What everyone needs to know

    /// What to tell someone about an error. It also notices if they have to
    /// sign in again.
    func words(for error: any Error) -> String {
        if error.isSignedOut { door.leave(self, because: error.words) }
        return error.words
    }

    func say(_ text: String, isBad: Bool = false) {
        note = Note(text: text, isBad: isBad)
        AccessibilityNotification.Announcement(text).post()
    }

    func forget(_ note: Note) {
        if self.note == note { self.note = nil }
    }

    /// Does something, and says if it didn't work.
    @discardableResult
    func attempt(_ work: () async throws -> Void) async -> Bool {
        do {
            try await work()
            return true
        } catch is CancellationError {
            return false
        } catch let error as URLError where error.code == .cancelled {
            return false
        } catch {
            say(words(for: error), isBad: true)
            return false
        }
    }

    func signOut() async {
        try? await server.signOut()
        door.leave(self)
    }
}

/// The pages that lie on top of each other.
enum Route: Hashable {
    case device(Int64)
    case files(device: Int64, path: String)
    case show(String)
}

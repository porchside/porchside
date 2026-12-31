import PorchsideCore
import SwiftUI

/// Whether someone is signed in, and how they get in.
@Observable
final class Door {
    private(set) var home: Home?
    /// Someone opened a link that signs in, and hasn't said yes to it.
    var invitation: Invitation?
    /// Why someone has to sign in again.
    var reason = ""

    private static let settings = UserDefaults.standard

    /// The last address, so that nobody has to type it again.
    var lastAddress: String { Self.settings.string(forKey: "address") ?? "" }

    init() {
        Passing.empty()
        guard let session = Vault.read(), !lastAddress.isEmpty, let user = Self.lastUser else { return }
        let server = Server(address: lastAddress, session: session, http: Connection.shared)
        home = Home(server: server, user: user, door: self)
    }

    func enter(_ server: Server, as user: User) {
        Self.settings.set(server.address(), forKey: "address")
        Self.lastUser = user
        Vault.write(server.session())
        reason = ""
        clear()
        home = Home(server: server, user: user, door: self)
    }

    /// Something that was still going on for someone who has left can't sign
    /// out whoever came after them.
    func leave(_ from: Home, because reason: String = "") {
        guard home === from else { return }
        self.reason = reason
        Vault.write(nil)
        Self.lastUser = nil
        clear()
        home = nil
    }

    /// The next person may not be allowed to see what this one did.
    private func clear() {
        home?.transfers.close()
        Pictures.forget()
        Passing.empty()
    }

    func open(_ url: URL) {
        invitation = readInvitation(link: url.absoluteString)
    }

    func accept(_ invitation: Invitation) async {
        let server = Server(address: invitation.address, session: nil, http: Connection.shared)
        do {
            let user = try await server.accept(secret: invitation.secret, device: Self.deviceName)
            // Whoever was here before is signed out for good.
            let before = home?.server
            enter(server, as: user)
            try? await before?.signOut()
        } catch {
            if let home { home.say(error.words, isBad: true) } else { reason = error.words }
        }
    }

    /// Remembered so that the app also opens while the server can't be reached.
    private(set) static var lastUser: User? {
        get {
            guard let name = settings.string(forKey: "user.name") else { return nil }
            return User(id: Int64(settings.integer(forKey: "user.id")), name: name, isAdmin: settings.bool(forKey: "user.admin"))
        }
        set {
            settings.set(newValue.map { Int($0.id) }, forKey: "user.id")
            settings.set(newValue?.name, forKey: "user.name")
            settings.set(newValue?.isAdmin, forKey: "user.admin")
        }
    }

    /// What this device is called in the list of phones and TVs. Apps only get
    /// to know the kind.
    static var deviceName: String {
        #if targetEnvironment(simulator)
        UIDevice.current.name
        #else
        UIDevice.current.localizedModel
        #endif
    }
}

/// Files that are only on their way to somewhere else.
nonisolated enum Passing {
    private static let folder = FileManager.default.temporaryDirectory.appending(path: "passing")

    /// A place where a file can have its own name.
    static func place(for name: String) throws -> URL {
        let own = folder.appending(path: UUID().uuidString)
        try FileManager.default.createDirectory(at: own, withIntermediateDirectories: true)
        return own.appending(path: name.replacing("/", with: "-"))
    }

    static func drop(_ file: URL) {
        try? FileManager.default.removeItem(at: file.deletingLastPathComponent())
    }

    static func empty() {
        try? FileManager.default.removeItem(at: folder)
    }
}

extension Error {
    /// What to tell someone about it.
    var words: String {
        (self as? Problem).map(explain(problem:)) ?? localizedDescription
    }

    var isSignedOut: Bool {
        if case .SignedOut = self as? Problem { true } else { false }
    }
}

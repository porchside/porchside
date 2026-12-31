#if os(tvOS)
import XCTest

/// Uses the app on an Apple TV with a real server and only the remote. They run
/// in this order.
@MainActor
final class TvTests: AppTests {
    func test1SigningIn() async throws {
        app.launch()
        picture("welcome")
        choose(app.buttons["Find it"], .down)
        let code = see(find("code")).label
        see(find("squares"))
        picture("code")
        // As if someone had said yes on their phone.
        try await World.signIn()
        try await World.ask("pair/code/\(code)", ["allow": true])
        see(app.buttons["device Attic"], seconds: 40)
        picture("devices")
    }

    func test2Films() async throws {
        try await openHome()
        go(to: "Movies")
        see(find("film Paper Lanterns"))
        picture("movies")
        for title in ["Paper Lanterns", "Night Garden", "Old Reel"] {
            choose(find("film \(title)"), .down, .right, .left, .up)
            try await watch(from: 3)
            picture("film \(title)")
            remote.press(.right)
            remote.press(.right)
            remote.press(.right)
            try await watch(from: 24)
            remote.press(.menu)
            if !find("film \(title)").waitForExistence(timeout: 4) { remote.press(.menu) }
            see(find("film \(title)"))
        }
    }

    func test3FilesAndTerminal() async throws {
        try await openHome()
        choose(app.buttons["device Attic"], .down, .left)
        see(find("use Files"))
        picture("device")
        choose(find("use Files"), .down, .left, .right)
        choose(find("file Notes"), .down, .right, .left, .up)
        choose(find("file garden.txt"), .down)
        see(words("Water the tomatoes"))
        picture("text")
        remote.press(.menu)
        see(find("file garden.txt"))
        remote.press(.menu)
        remote.press(.menu)
        choose(find("use Terminal"), .right, .down, .left)
        let terminal = see(find("terminal"))
        try await until("there is a prompt") { (terminal.value as? String ?? "").contains("%") || (terminal.value as? String ?? "").contains("$") }
        picture("terminal")
    }

    func test4Screen() async throws {
        try await openHome()
        choose(app.buttons["device Attic"], .down, .left)
        choose(find("use Screen"), .right, .down, .left)
        see(find("screen password"))
        picture("screen, sign in")
    }

    func test5Settings() async throws {
        try await openHome()
        go(to: "Settings")
        see(find("settings Phones and TVs"))
        picture("settings")
    }
}
#endif

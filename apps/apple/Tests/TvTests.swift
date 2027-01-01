#if os(tvOS)
import XCTest

/// Uses the app on an Apple TV with a real server and only the remote. They run
/// in this order.
@MainActor
final class TvTests: AppTests {
    func test1SigningIn() async throws {
        app.launch()
        picture("welcome")
        try choose(app.buttons["Find it"])
        let code = try see(find("code")).label
        try see(find("squares"))
        picture("code")
        // As if someone had said yes on their phone.
        try await World.signIn()
        try await World.ask("pair/code/\(code)", ["allow": true])
        try see(app.buttons["device Attic"], seconds: 40)
        picture("devices")
    }

    func test2Films() async throws {
        try await openHome()
        try go(to: "Movies")
        try see(find("film Paper Lanterns"))
        picture("movies")
        for title in ["Paper Lanterns", "Night Garden", "Old Reel"] {
            try choose(find("film \(title)"))
            try await watch(from: 3)
            picture("film \(title)")
            remote.press(.right)
            remote.press(.right)
            remote.press(.right)
            try await watch(from: 24)
            remote.press(.menu)
            if !find("film \(title)").waitForExistence(timeout: 4) { remote.press(.menu) }
            try see(find("film \(title)"))
        }
    }

    func test3FilesAndTerminal() async throws {
        try await openHome()
        try choose(app.buttons["device Attic"])
        try see(find("use Files"))
        picture("device")
        try choose(find("use Files"))
        try choose(find("file Notes"))
        try choose(find("file garden.txt"))
        try see(words("Water the tomatoes"))
        picture("text")
        remote.press(.menu)
        try see(find("file garden.txt"))
        remote.press(.menu)
        remote.press(.menu)
        try choose(find("use Terminal"))
        let terminal = try see(find("terminal"))
        try await until("there is a prompt") { (terminal.value as? String ?? "").contains("%") || (terminal.value as? String ?? "").contains("$") }
        try choose(find("command"))
        try type("echo sum-$((40 + 2))")
        try await until("the sum is there") { (terminal.value as? String ?? "").contains("sum-42") }
        picture("terminal")
    }

    func test4Screen() async throws {
        try await openHome()
        try choose(app.buttons["device Attic"])
        try choose(find("use Screen"))
        try see(find("screen password"))
        picture("screen, sign in")
        // It suggests the name that the server uses for SSH.
        try choose(find("screen name"))
        try type(World.screenName, instead: 20)
        // The keyboard goes on with the password.
        try await Task.sleep(for: .seconds(2))
        try type(World.screenPassword)
        try gone(find("screen password"), seconds: 60)
        // The remote does nothing before that.
        try gone(words("Opening the screen"), seconds: 60)
        try await Task.sleep(for: .seconds(3))
        for _ in 0 ..< 4 { remote.press(.right) }
        picture("screen")
        remote.press(.playPause)
        try see(app.buttons["Back to the screen"])
        picture("screen, tools")
        try choose(find("typing"))
        try type("touch /tmp/typed-by-an-apple-tv")
        try choose(app.buttons["Enter"])
        try choose(app.buttons["Close the screen"])
        try see(find("use Screen"))
    }

    func test5Settings() async throws {
        try await openHome()
        try go(to: "Settings")
        try see(find("settings Phones and TVs"))
        picture("settings")
        try choose(find("settings People"))
        try choose(app.buttons["Add someone"])
        try see(find("person name"))
        picture("add someone")
        remote.press(.menu)
        try gone(find("person name"))
        try see(app.buttons["Add someone"])
    }
}
#endif

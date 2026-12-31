#if os(tvOS)
import XCTest

/// Uses the app on an Apple TV with a real server and only the remote. They run
/// in this order.
@MainActor
final class TvTests: AppTests {
    func test1SigningIn() async throws {
        app.launch()
        picture("welcome")
        choose(app.buttons["Find it"])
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
            choose(find("film \(title)"))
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
        choose(app.buttons["device Attic"])
        see(find("use Files"))
        picture("device")
        choose(find("use Files"))
        choose(find("file Notes"))
        choose(find("file garden.txt"))
        see(words("Water the tomatoes"))
        picture("text")
        remote.press(.menu)
        see(find("file garden.txt"))
        remote.press(.menu)
        remote.press(.menu)
        choose(find("use Terminal"))
        let terminal = see(find("terminal"))
        try await until("there is a prompt") { (terminal.value as? String ?? "").contains("%") || (terminal.value as? String ?? "").contains("$") }
        choose(find("command"))
        type("echo sum-$((40 + 2))")
        try await until("the sum is there") { (terminal.value as? String ?? "").contains("sum-42") }
        picture("terminal")
    }

    func test4Screen() async throws {
        try await openHome()
        choose(app.buttons["device Attic"])
        choose(find("use Screen"))
        see(find("screen password"))
        picture("screen, sign in")
        // It suggests the name that the server uses for SSH.
        choose(find("screen name"))
        type(World.screenName, instead: 20)
        // The keyboard goes on with the password.
        try await Task.sleep(for: .seconds(2))
        type(World.screenPassword)
        gone(find("screen password"), seconds: 60)
        try await Task.sleep(for: .seconds(5))
        for _ in 0 ..< 4 { remote.press(.right) }
        picture("screen")
        remote.press(.playPause)
        see(app.buttons["Back to the screen"])
        picture("screen, tools")
        choose(find("typing"))
        type("touch /tmp/typed-by-an-apple-tv")
        choose(app.buttons["Enter"])
        choose(app.buttons["Close the screen"])
        see(find("use Screen"))
    }

    func test5Settings() async throws {
        try await openHome()
        go(to: "Settings")
        see(find("settings Phones and TVs"))
        picture("settings")
    }
}
#endif

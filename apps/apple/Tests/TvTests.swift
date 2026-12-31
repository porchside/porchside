#if os(tvOS)
import XCTest

/// Uses the app on an Apple TV with a real server and only the remote. They run
/// in this order.
@MainActor
final class TvTests: AppTests {
    private let remote = XCUIRemote.shared

    /// Moves until something is chosen. The ways are tried one after the other.
    private func reach(_ thing: XCUIElement, _ ways: [XCUIRemote.Button], file: StaticString = #filePath, line: UInt = #line) {
        see(thing, file: file, line: line)
        for _ in 0 ..< 4 {
            for way in ways {
                for _ in 0 ..< 6 {
                    if thing.hasFocus { return }
                    remote.press(way)
                }
            }
        }
        XCTAssertTrue(thing.hasFocus, "The remote can't get to \(thing)", file: file, line: line)
    }

    private func choose(_ thing: XCUIElement, _ ways: XCUIRemote.Button..., file: StaticString = #filePath, line: UInt = #line) {
        reach(thing, ways, file: file, line: line)
        remote.press(.select)
    }

    private func openApp() {
        app.launch()
        see(app.buttons["device Attic"], seconds: 60)
    }

    private func go(to room: String) {
        for _ in 0 ..< 6 where !app.tabBars.buttons.allElementsBoundByIndex.contains(where: \.hasFocus) { remote.press(.up) }
        reach(app.tabBars.buttons[room], [.right, .left])
    }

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
        openApp()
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
        openApp()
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
        openApp()
        choose(app.buttons["device Attic"], .down, .left)
        choose(find("use Screen"), .right, .down, .left)
        see(find("screen password"))
        picture("screen, sign in")
    }

    func test5Settings() async throws {
        openApp()
        go(to: "Settings")
        see(find("settings Phones and TVs"))
        picture("settings")
    }
}
#endif

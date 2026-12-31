import XCTest

/// Takes the pictures for the README, with the made-up devices from
/// e2e/demo-server.sh. They run in this order.
@MainActor
final class Pictures: AppTests {
    private func still(_ name: String, after seconds: Double = 3) async throws {
        // Posters and photos are still on their way.
        try await Task.sleep(for: .seconds(seconds))
        picture(name)
    }

    /// Opens something on a page.
    private func open(_ name: String) {
        #if os(tvOS)
        choose(find(name), .down, .right, .left, .up)
        #else
        see(find(name)).tap()
        #endif
    }

    /// Phones are held upright and tablets aren't.
    private func hold() {
        #if os(iOS)
        XCUIDevice.shared.orientation = UIDevice.current.userInterfaceIdiom == .phone ? .portrait : .landscapeLeft
        #endif
    }

    /// Films and other screens are wide.
    private func turn() {
        #if os(iOS)
        if UIDevice.current.userInterfaceIdiom == .phone { XCUIDevice.shared.orientation = .landscapeLeft }
        #endif
    }

    func test1Devices() async throws {
        #if os(tvOS)
        try await World.signIn(as: "Maya")
        app.launch()
        choose(app.buttons["Find it"], .down)
        let code = see(find("code")).label
        see(find("squares"))
        try await still("code")
        try await World.ask("pair/code/\(code)", ["allow": true])
        #else
        hold()
        try await openLink("Maya")
        #endif
        see(app.buttons["device Attic server"], seconds: 40)
        try await still("devices")
    }

    func test2Films() async throws {
        hold()
        try await openHome(owner: "Maya", device: "Attic server")
        go(to: "Movies")
        see(find("film Sintel"))
        #if os(tvOS)
        remote.press(.down)
        #endif
        try await still("movies")
        turn()
        open("film Sintel")
        see(words("Subtitles come from"), seconds: 60)
        try await still("player", after: 2)
    }

    func test3Files() async throws {
        hold()
        try await openHome(owner: "Maya", device: "Attic server")
        open("device Attic server")
        try await still("device", after: 1)
        for name in ["use Files", "file Photos", "file Summer"] { open(name) }
        see(find("file IMG_2041.jpg"))
        try await still("files", after: 5)
    }

    #if os(iOS)
    func test4Terminal() async throws {
        hold()
        try await openHome(owner: "Maya", device: "Attic server")
        open("device Attic server")
        open("use Terminal")
        let terminal = see(find("terminal"))
        try await until("there is a prompt") { (terminal.value as? String ?? "").contains("maya") }
        for line in ["ls", "du -sh Photos Movies", "df -h /"] { app.typeText(line + "\n") }
        try await still("terminal")
    }

    func test5Screen() async throws {
        hold()
        try await openHome(owner: "Maya", device: "Attic server")
        open("device Attic server")
        open("use Screen")
        openScreen()
        turn()
        try await still("screen", after: 5)
    }
    #endif
}

#if os(tvOS)
/// What the video in the README shows. The workflow records the screen, and
/// needs to know when it began and ended.
@MainActor
final class Tour: AppTests {
    private func press(_ button: XCUIRemote.Button, _ times: Int = 1) async throws {
        for _ in 0 ..< times {
            remote.press(button)
            try await Task.sleep(for: .milliseconds(650))
        }
    }

    func testTour() async throws {
        try await openHome(owner: "Maya", device: "Attic server")
        go(to: "Movies")
        see(find("film Sintel"))
        try await press(.left)
        reach(app.buttons["device Attic server"], [.down, .left])
        try await Task.sleep(for: .seconds(3))
        print("The tour begins at \(Date.now.timeIntervalSince1970)")
        try await press(.right, 3)
        try await press(.down)
        try await press(.up, 2)
        try await press(.right)
        try await Task.sleep(for: .seconds(1))
        try await press(.down)
        try await press(.right, 2)
        try await press(.left, 2)
        remote.press(.select)
        see(words("Subtitles come from"), seconds: 60)
        try await Task.sleep(for: .seconds(8))
        print("The tour ends at \(Date.now.timeIntervalSince1970)")
    }
}
#endif

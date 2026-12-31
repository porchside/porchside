import XCTest

/// The server that the tests use, from e2e/phone-server.sh.
enum World {
    static let address = value("PORCHSIDE_ADDRESS")
    static let password = value("OWNER_PASSWORD")
    static let screenName = value("SCREEN_NAME")
    static let screenPassword = value("SCREEN_PASSWORD")

    private static func value(_ name: String) -> String { ProcessInfo.processInfo.environment[name] ?? "" }

    /// Asks the server for something, as the owner does in a browser.
    @discardableResult
    static func ask(_ path: String, _ form: [String: Any]) async throws -> [String: Any] {
        var request = URLRequest(url: URL(string: "\(address)/api/\(path)")!)
        request.httpMethod = "POST"
        request.setValue("application/json", forHTTPHeaderField: "Content-Type")
        request.httpBody = try JSONSerialization.data(withJSONObject: form)
        let (body, answer) = try await URLSession.shared.data(for: request)
        let status = (answer as? HTTPURLResponse)?.statusCode ?? 0
        guard (200 ..< 300).contains(status) else { throw URLError(.badServerResponse, userInfo: ["status": status, "path": path]) }
        return (try? JSONSerialization.jsonObject(with: body)) as? [String: Any] ?? [:]
    }

    static func signIn(as name: String = "Alex") async throws {
        try await ask("login", ["name": name, "password": password])
    }
}

@MainActor
class AppTests: XCTestCase {
    let app = XCUIApplication()

    override func setUp() async throws {
        continueAfterFailure = false
        // So that nobody has to type it, which takes long with a remote.
        app.launchArguments = ["-address", World.address]
    }

    override func tearDown() async throws {
        if let run = testRun, !run.hasSucceeded {
            picture("problem in \(name)")
            print(app.debugDescription)
        }
    }

    /// Opens the app where someone is signed in, no matter what the tests
    /// before this one did.
    func openHome(owner: String = "Alex", device: String = "Attic") async throws {
        app.launch()
        if app.buttons["device \(device)"].waitForExistence(timeout: 30) { return }
        try await openLink(owner)
        see(app.buttons["device \(device)"], seconds: 60)
    }

    /// As if the camera had read the picture on another screen.
    func openLink(_ owner: String) async throws {
        try await World.signIn(as: owner)
        let offer = try await World.ask("pair/offer", ["address": World.address])
        var link = URLComponents(string: "porchside://pair")!
        link.queryItems = [URLQueryItem(name: "server", value: World.address), URLQueryItem(name: "secret", value: offer["secret"] as? String)]
        app.open(link.url!)
        let yes = see(app.alerts.buttons["Sign in"])
        #if os(tvOS)
        choose(yes)
        #else
        yes.tap()
        #endif
    }

    /// Whatever has this name, no matter what kind of thing it is.
    func find(_ name: String) -> XCUIElement {
        app.descendants(matching: .any).matching(identifier: name).firstMatch
    }

    /// Text that begins like this.
    func words(_ start: String) -> XCUIElement {
        app.staticTexts.matching(NSPredicate(format: "label BEGINSWITH %@", start)).firstMatch
    }

    @discardableResult
    func see(_ thing: XCUIElement, seconds: TimeInterval = 30, file: StaticString = #filePath, line: UInt = #line) -> XCUIElement {
        XCTAssertTrue(thing.waitForExistence(timeout: seconds), "\(thing) isn't there", file: file, line: line)
        return thing
    }

    func gone(_ thing: XCUIElement, seconds: TimeInterval = 20, file: StaticString = #filePath, line: UInt = #line) {
        XCTAssertTrue(thing.waitForNonExistence(timeout: seconds), "\(thing) is still there", file: file, line: line)
    }

    func until(_ what: String, seconds: TimeInterval = 40, file: StaticString = #filePath, line: UInt = #line, _ isTrue: () -> Bool) async throws {
        let end = Date.now.addingTimeInterval(seconds)
        while Date.now < end {
            if isTrue() { return }
            try await Task.sleep(for: .milliseconds(300))
        }
        XCTFail("Not within \(Int(seconds)) seconds: \(what)", file: file, line: line)
    }

    /// Keeps what is on the screen.
    func picture(_ name: String) {
        let shot = XCTAttachment(screenshot: XCUIScreen.main.screenshot())
        shot.name = name
        shot.lifetime = .keepAlways
        add(shot)
    }

    #if os(tvOS)
    // With the remote

    let remote = XCUIRemote.shared

    /// Moves towards something, like someone who looks at the TV.
    func reach(_ thing: XCUIElement, file: StaticString = #filePath, line: UInt = #line) {
        _ = thing.waitForExistence(timeout: 10)
        let chosen = app.descendants(matching: .any).matching(NSPredicate(format: "hasFocus == true"))
        var before = CGRect.null
        var isAcross = false
        for _ in 0 ..< 40 {
            // What is further down isn't there until someone gets near it.
            guard thing.exists else {
                remote.press(.down)
                continue
            }
            if thing.hasFocus { return }
            let here = chosen.allElementsBoundByIndex.last?.frame ?? .null
            // There is nothing in that direction, so the other one comes first.
            if here == before { isAcross.toggle() }
            before = here
            remote.press(here.isNull ? .down : way(from: here, to: thing.frame, isAcross: isAcross))
        }
        let here = chosen.allElementsBoundByIndex.map { "\($0.identifier) \($0.label) \($0.frame)" }
        XCTFail("The remote can't get to \(thing), and is at \(here)", file: file, line: line)
    }

    private func way(from: CGRect, to: CGRect, isAcross: Bool) -> XCUIRemote.Button {
        let (right, down) = (to.midX - from.midX, to.midY - from.midY)
        let across: XCUIRemote.Button? = abs(right) * 4 < from.width + to.width ? nil : right > 0 ? .right : .left
        let along: XCUIRemote.Button? = abs(down) * 4 < from.height + to.height ? nil : down > 0 ? .down : .up
        return (isAcross ? across ?? along : along ?? across) ?? (abs(down) > abs(right) ? (down > 0 ? .down : .up) : right > 0 ? .right : .left)
    }

    func choose(_ thing: XCUIElement, file: StaticString = #filePath, line: UInt = #line) {
        reach(thing, file: file, line: line)
        remote.press(.select)
    }

    /// The keyboard of a TV fills the whole screen. It begins at the letter a,
    /// and has a button at the bottom for being done.
    func type(_ text: String, instead old: Int = 0, file: StaticString = #filePath, line: UInt = #line) {
        see(app.keyboards.firstMatch, file: file, line: line)
        app.typeText(String(repeating: XCUIKeyboardKey.delete.rawValue, count: old) + text)
        for _ in 0 ..< 3 { remote.press(.down) }
        remote.press(.select)
    }

    func go(to room: String) {
        for _ in 0 ..< 6 where !app.tabBars.buttons.allElementsBoundByIndex.contains(where: \.hasFocus) { remote.press(.up) }
        reach(app.tabBars.buttons[room])
    }
    #else
    // With fingers

    func go(to room: String) {
        let button = app.tabBars.buttons[room].exists ? app.tabBars.buttons[room] : app.buttons[room].firstMatch
        see(button).tap()
    }

    func type(_ text: String, into name: String) {
        let field = see(find(name))
        field.tap()
        field.typeText(text)
    }

    /// Phones offer to keep the password.
    func noThanks() {
        for one in [app, XCUIApplication(bundleIdentifier: "com.apple.springboard")] {
            let button = one.buttons["Not Now"]
            if button.waitForExistence(timeout: 2) { button.tap() }
        }
    }

    func openScreen() {
        let name = find("screen name")
        see(name)
        picture("screen, sign in")
        // It suggests the name that the server uses for SSH.
        name.tap()
        name.press(forDuration: 1)
        if app.menuItems["Select All"].waitForExistence(timeout: 3) { app.menuItems["Select All"].tap() }
        name.typeText(XCUIKeyboardKey.delete.rawValue + World.screenName)
        type(World.screenPassword + "\n", into: "screen password")
        see(app.buttons["Keyboard"], seconds: 60)
        noThanks()
    }
    #endif

    // Films

    /// The second that the subtitles belong to.
    var saidSecond: Double? {
        let text = words("This is second")
        guard text.exists else { return nil }
        return Double(text.label.split(separator: " ").last ?? "")
    }

    /// The second that is really on the screen, from the white line that goes
    /// from left to right in the test's films.
    func shownSecond() -> Double? {
        guard let picture = XCUIScreen.main.screenshot().image.cgImage else { return nil }
        let width = picture.width, height = picture.height
        var pixels = [UInt8](repeating: 0, count: width * height * 4)
        let sheet = CGContext(
            data: &pixels, width: width, height: height, bitsPerComponent: 8, bytesPerRow: width * 4,
            space: CGColorSpaceCreateDeviceRGB(), bitmapInfo: CGImageAlphaInfo.premultipliedLast.rawValue
        )
        sheet?.draw(picture, in: CGRect(x: 0, y: 0, width: width, height: height))
        // The film is as wide as the screen, except on a screen that is wider.
        let film = min(Double(width), Double(height) * 16 / 9)
        let left = (Double(width) - film) / 2
        let isWhite = { (x: Int, y: Int) in pixels[(y * width + x) * 4 ..< (y * width + x) * 4 + 3].allSatisfy { $0 > 235 } }
        // Well above the middle, where no button and no subtitle is.
        let rows = [0.2, 0.25, 0.3].map { Int(Double(height) / 2 - film * 9 / 16 * $0) }
        let columns = (0 ..< width).filter { x in rows.allSatisfy { isWhite(x, $0) } }
        guard let first = columns.first, let last = columns.last, Double(last - first) < film / 40 else { return nil }
        return (Double(first + last) / 2 - left) / film * 60
    }

    /// Checks that a film goes on, and that its picture and subtitles belong together.
    func watch(from second: Double, file: StaticString = #filePath, line: UInt = #line) async throws {
        try await until("the film is after second \(second)", seconds: 60, file: file, line: line) { (saidSecond ?? 0) > second }
        var last = ""
        for _ in 0 ..< 8 {
            if let shown = shownSecond(), let said = saidSecond {
                if abs(shown - said) < 2.5 { return }
                last = "The picture is at \(shown), and the subtitles are at \(said)"
            } else {
                last = "The line can't be found in the picture"
            }
            try await Task.sleep(for: .milliseconds(700))
        }
        XCTFail(last, file: file, line: line)
    }
}

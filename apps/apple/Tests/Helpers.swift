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

/// Ends a test at the first thing that isn't as it should be. The rest would
/// only wait for things that can't come.
struct Ended: Error {}

@MainActor
class AppTests: XCTestCase {
    let app = XCUIApplication()

    private func giveUp(_ why: String, _ file: StaticString, _ line: UInt) throws -> Never {
        XCTFail(why, file: file, line: line)
        throw Ended()
    }

    override func setUp() async throws {
        // So that nobody has to type it, which takes long with a remote.
        app.launchArguments = ["-address", World.address]
    }

    override func tearDown() async throws {
        if let run = testRun, run.totalFailureCount > 0 {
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
        try see(app.buttons["device \(device)"], seconds: 60)
    }

    /// As if the camera had read the picture on another screen.
    func openLink(_ owner: String) async throws {
        try await World.signIn(as: owner)
        let offer = try await World.ask("pair/offer", ["address": World.address])
        var link = URLComponents(string: "porchside://pair")!
        link.queryItems = [URLQueryItem(name: "server", value: World.address), URLQueryItem(name: "secret", value: offer["secret"] as? String)]
        app.open(link.url!)
        let yes = try see(app.alerts.buttons["Sign in"])
        #if os(tvOS)
        try choose(yes)
        #else
        try ready(yes).tap()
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
    func see(_ thing: XCUIElement, seconds: TimeInterval = 30, file: StaticString = #filePath, line: UInt = #line) throws -> XCUIElement {
        guard thing.waitForExistence(timeout: seconds) else { try giveUp("\(thing) isn't there", file, line) }
        return thing
    }

    func gone(_ thing: XCUIElement, seconds: TimeInterval = 20, file: StaticString = #filePath, line: UInt = #line) throws {
        guard thing.waitForNonExistence(timeout: seconds) else { try giveUp("\(thing) is still there", file, line) }
    }

    func until(_ what: String, seconds: TimeInterval = 40, file: StaticString = #filePath, line: UInt = #line, _ isTrue: () -> Bool) async throws {
        let end = Date.now.addingTimeInterval(seconds)
        while Date.now < end {
            if isTrue() { return }
            try await Task.sleep(for: .milliseconds(300))
        }
        try giveUp("Not within \(Int(seconds)) seconds: \(what)", file, line)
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

    /// Opens something on a page.
    func open(_ name: String, file: StaticString = #filePath, line: UInt = #line) throws {
        try choose(find(name), file: file, line: line)
    }

    let remote = XCUIRemote.shared

    /// Moves towards something, like someone who looks at the TV.
    func reach(_ thing: XCUIElement, file: StaticString = #filePath, line: UInt = #line) throws {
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
        try giveUp("The remote can't get to \(thing), and is at \(here)", file, line)
    }

    private func way(from: CGRect, to: CGRect, isAcross: Bool) -> XCUIRemote.Button {
        let (right, down) = (to.midX - from.midX, to.midY - from.midY)
        let across: XCUIRemote.Button? = abs(right) * 4 < from.width + to.width ? nil : right > 0 ? .right : .left
        let along: XCUIRemote.Button? = abs(down) * 4 < from.height + to.height ? nil : down > 0 ? .down : .up
        return (isAcross ? across ?? along : along ?? across) ?? (abs(down) > abs(right) ? (down > 0 ? .down : .up) : right > 0 ? .right : .left)
    }

    func choose(_ thing: XCUIElement, file: StaticString = #filePath, line: UInt = #line) throws {
        try reach(thing, file: file, line: line)
        remote.press(.select)
    }

    /// The keyboard of a TV fills the whole screen. It begins at the letter a,
    /// and has a button at the bottom for being done.
    func type(_ text: String, instead old: Int = 0, file: StaticString = #filePath, line: UInt = #line) throws {
        try see(app.keyboards.firstMatch, file: file, line: line)
        app.typeText(String(repeating: XCUIKeyboardKey.delete.rawValue, count: old) + text)
        for _ in 0 ..< 3 { remote.press(.down) }
        remote.press(.select)
    }

    func go(to room: String) throws {
        for _ in 0 ..< 6 where !app.tabBars.buttons.allElementsBoundByIndex.contains(where: \.hasFocus) { remote.press(.up) }
        try reach(app.tabBars.buttons[room])
    }
    #else
    // With fingers

    /// Something that stands still and that nothing covers. Otherwise a tap
    /// goes nowhere, without an error.
    func ready(_ thing: XCUIElement, file: StaticString = #filePath, line: UInt = #line) throws -> XCUIElement {
        try see(thing, file: file, line: line)
        var before = CGRect.null
        for _ in 0 ..< 20 {
            let here = (try? thing.snapshot().frame) ?? .null
            if !here.isNull, here == before, thing.isHittable { return thing }
            before = here
            Thread.sleep(forTimeInterval: 0.2)
        }
        // It may be further down, and a tap goes there by itself.
        return thing
    }

    /// Opens something on a page.
    func open(_ name: String, file: StaticString = #filePath, line: UInt = #line) throws {
        tapUntilGone(try ready(find(name), file: file, line: line))
    }

    /// Closes a page that iOS shows over the app. If a tap comes too early,
    /// that page hides its buttons instead, until someone touches it.
    func leave(with button: XCUIElement, backTo thing: XCUIElement, file: StaticString = #filePath, line: UInt = #line) throws {
        for _ in 0 ..< 6 {
            if button.exists, button.isHittable { button.tap() } else { app.coordinate(withNormalizedOffset: CGVector(dx: 0.5, dy: 0.6)).tap() }
            for _ in 0 ..< 12 {
                Thread.sleep(forTimeInterval: 0.3)
                if thing.exists, thing.isHittable { return }
            }
        }
        try giveUp("\(thing) doesn't come back", file, line)
    }

    /// While a page is still on its way in or out, nothing hears a tap.
    func tapUntilGone(_ thing: XCUIElement) {
        for _ in 0 ..< 3 {
            thing.tap()
            for _ in 0 ..< 12 {
                Thread.sleep(forTimeInterval: 0.3)
                if !thing.exists || !thing.isHittable { return }
            }
        }
    }

    func go(to room: String) throws {
        // Below the page on an iPhone, and beside it on an iPad.
        let places = [app.tabBars.buttons[room], app.cells[room].firstMatch, app.buttons[room].firstMatch]
        try ready(places.first(where: \.exists) ?? places[0]).tap()
    }

    func type(_ text: String, into name: String) throws {
        let field = try ready(find(name))
        field.tap()
        field.typeText(text)
    }

    /// What is further down isn't there until someone gets near it.
    func scroll(to thing: XCUIElement) {
        for _ in 0 ..< 10 where !thing.isHittable { app.swipeUp(velocity: .slow) }
    }

    /// Phones offer to keep the password.
    func noThanks() {
        for one in [app, XCUIApplication(bundleIdentifier: "com.apple.springboard")] {
            let button = one.buttons["Not Now"]
            if button.waitForExistence(timeout: 2) { button.tap() }
        }
    }

    /// The buttons of the player go away by themselves, and come back when
    /// someone touches the film. On a slow machine they can go just before a
    /// tap, so this taps where the button was, and looks at what came of it.
    func tapInFilm(_ name: String, file: StaticString = #filePath, line: UInt = #line, until isDone: () -> Bool) async throws {
        let button = app.buttons[name]
        for _ in 0 ..< 4 {
            for _ in 0 ..< 8 {
                if button.waitForExistence(timeout: 1.5), let place = try? button.snapshot().frame, !place.isEmpty {
                    app.coordinate(withNormalizedOffset: .zero).withOffset(CGVector(dx: place.midX, dy: place.midY)).tap()
                    break
                }
                app.coordinate(withNormalizedOffset: CGVector(dx: 0.5, dy: 0.2)).tap()
            }
            // A film that is converted may have to begin anew for it.
            let end = Date.now.addingTimeInterval(25)
            while Date.now < end {
                if isDone() { return }
                try await Task.sleep(for: .milliseconds(300))
            }
        }
        try giveUp("\(name) doesn't do anything", file, line)
    }

    /// The film can always be touched, with or without buttons on it.
    var isInFilm: Bool {
        app.descendants(matching: .any).matching(NSPredicate(format: "label IN {'Hide the buttons', 'Show the buttons'}")).firstMatch.exists
    }

    /// iOS may offer to keep the password at any moment, right over the button.
    func openKeyboard(file: StaticString = #filePath, line: UInt = #line) throws {
        let button = app.buttons["Keyboard"]
        for _ in 0 ..< 5 {
            if button.isHittable {
                button.tap()
                if app.keyboards.firstMatch.waitForExistence(timeout: 5) { return }
            }
            noThanks()
        }
        try giveUp("The keyboard doesn't come", file, line)
    }

    func openScreen() throws {
        let name = try ready(find("screen name"))
        picture("screen, sign in")
        // It suggests the name that the server uses for SSH.
        name.tap()
        name.press(forDuration: 1)
        if app.menuItems["Select All"].waitForExistence(timeout: 3) { app.menuItems["Select All"].tap() }
        name.typeText(XCUIKeyboardKey.delete.rawValue + World.screenName)
        try type(World.screenPassword + "\n", into: "screen password")
        // Asking for anything while iOS begins to offer this can hang.
        Thread.sleep(forTimeInterval: 6)
        noThanks()
        try see(app.buttons["Keyboard"], seconds: 60)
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
        try giveUp(last, file, line)
    }
}

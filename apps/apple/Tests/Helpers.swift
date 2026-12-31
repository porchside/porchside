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

    static func signIn() async throws {
        try await ask("login", ["name": "Alex", "password": password])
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

    func gone(_ thing: XCUIElement, file: StaticString = #filePath, line: UInt = #line) {
        XCTAssertTrue(thing.waitForNonExistence(timeout: 20), "\(thing) is still there", file: file, line: line)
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

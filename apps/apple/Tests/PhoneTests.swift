#if os(iOS)
import XCTest

/// Uses the app on an iPhone or iPad with a real server. They run in this order.
@MainActor
final class PhoneTests: AppTests {
    private func openApp() {
        app.launch()
        see(app.buttons["device Attic"], seconds: 40)
    }

    private func go(to room: String) {
        let button = app.tabBars.buttons[room].exists ? app.tabBars.buttons[room] : app.buttons[room].firstMatch
        see(button).tap()
    }

    private func type(_ text: String, into name: String) {
        let field = see(find(name))
        field.tap()
        field.typeText(text)
    }

    /// Phones offer to keep the password.
    private func noThanks() {
        for one in [app, XCUIApplication(bundleIdentifier: "com.apple.springboard")] {
            let button = one.buttons["Not Now"]
            if button.waitForExistence(timeout: 2) { button.tap() }
        }
    }

    func test1SigningIn() async throws {
        app.launchArguments = ["-address", ""]
        app.launch()
        type(World.address, into: "address")
        picture("welcome")
        app.buttons["Find it"].tap()
        type("Alex", into: "name")
        type("wrong password", into: "password")
        app.buttons["Sign in"].tap()
        see(find("problem"))
        // Someone who comes back to a password field starts anew.
        type(World.password, into: "password")
        app.buttons["Sign in"].tap()
        noThanks()
        see(app.buttons["device Attic"], seconds: 40)
        see(app.buttons["device Garden shed"])
        picture("devices")
    }

    func test2Files() async throws {
        openApp()
        app.buttons["device Attic"].tap()
        see(find("use Files"))
        picture("device")
        find("use Files").tap()
        see(find("file Notes"))
        picture("files")

        app.buttons["Add"].firstMatch.tap()
        see(app.buttons["New folder"]).tap()
        type("Seeds", into: "file name")
        app.buttons["Create folder"].tap()
        see(find("file Seeds")).press(forDuration: 1)
        see(app.buttons["Rename"]).tap()
        type(" 2027", into: "file name")
        app.buttons["Rename"].firstMatch.tap()
        see(find("file Seeds 2027")).press(forDuration: 1)
        see(app.buttons["Delete"]).tap()
        gone(app.buttons["Send to a device"])
        see(app.buttons["Delete"]).tap()
        gone(find("file Seeds 2027"))

        see(find("file Notes")).tap()
        see(find("file garden.txt")).press(forDuration: 1)
        see(app.buttons["Send to a device"]).tap()
        see(find("to Kitchen")).tap()
        see(find("folder Pictures")).tap()
        see(app.buttons["To Pictures"]).tap()
        see(find("note"))
        see(find("file garden.txt")).tap()
        see(app.buttons["Done"].firstMatch)
        picture("text")
        app.buttons["Done"].firstMatch.tap()

        app.navigationBars.buttons.firstMatch.tap()
        see(find("file Pictures")).tap()
        see(find("file garden.txt"))
    }

    func test3Films() async throws {
        openApp()
        go(to: "Movies")
        see(find("film Paper Lanterns"))
        see(find("show The Long Porch"))
        picture("movies")
        // One that it plays by itself, one with a sound that it doesn't know,
        // and one that has to be converted.
        for title in ["Paper Lanterns", "Night Garden", "Old Reel"] {
            see(find("film \(title)")).tap()
            try await watch(from: 3)
            picture("film \(title)")
            app.coordinate(withNormalizedOffset: CGVector(dx: 0.5, dy: 0.2)).tap()
            see(app.buttons["Forward 30 seconds"]).tap()
            try await watch(from: 31)
            if !app.buttons["Close"].exists { app.coordinate(withNormalizedOffset: CGVector(dx: 0.5, dy: 0.2)).tap() }
            see(app.buttons["Close"]).tap()
            gone(app.buttons["Close"])
        }
        // It remembers where someone was.
        see(app.staticTexts["Carry on watching"])
        see(find("show The Long Porch")).tap()
        see(find("film Episode 1"))
        picture("show")
    }

    func test4Terminal() async throws {
        openApp()
        app.buttons["device Attic"].tap()
        see(find("use Terminal")).tap()
        let terminal = see(find("terminal"))
        let shown = { terminal.value as? String ?? "" }
        try await until("there is a prompt") { shown().contains("$") || shown().contains("%") }
        app.typeText("echo sum-$((40 + 2))\n")
        try await until("the sum is there") { shown().contains("sum-42") }
        app.buttons["Ctrl"].tap()
        app.typeText("l")
        try await until("the terminal is empty") { !shown().contains("sum-42") }
        app.typeText("ls\n")
        try await until("the folders are there") { shown().contains("Notes") }
        picture("terminal")
        app.buttons["Close"].firstMatch.tap()
        see(find("use Terminal"))
    }

    func test5Screen() async throws {
        openApp()
        app.buttons["device Attic"].tap()
        see(find("use Screen")).tap()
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
        try await Task.sleep(for: .seconds(3))
        app.buttons["Keyboard"].tap()
        app.typeText("touch /tmp/typed-by-an-iphone\n")
        try await Task.sleep(for: .seconds(2))
        picture("screen")
        app.buttons["Close"].firstMatch.tap()
        see(find("use Screen"))
    }

    func test6Settings() async throws {
        openApp()
        go(to: "Settings")
        see(find("settings You"))
        picture("settings")
        while !find("licences").isHittable { app.swipeUp() }
        find("licences").tap()
        see(words("async-trait"))
        app.navigationBars.buttons.firstMatch.tap()
        see(find("settings People")).tap()
        see(app.buttons["Add someone"]).tap()
        type("Sam", into: "person name")
        type("a long enough password", into: "first password")
        app.buttons["Add"].firstMatch.tap()
        see(app.staticTexts["Sam"])
        picture("people")
        app.navigationBars.buttons.firstMatch.tap()

        see(find("settings Phones and TVs")).tap()
        see(app.buttons["Add a phone"]).tap()
        see(find("squares"))
        picture("add a phone")
        app.buttons["Done"].firstMatch.tap()

        let tv = try await World.ask("pair", ["name": "Test TV"])
        see(app.buttons["Add a TV"]).tap()
        type(tv["code"] as? String ?? "", into: "tv code")
        app.buttons["Next"].tap()
        see(app.buttons["Yes, sign it in"])
        picture("add a tv")
        app.buttons["Yes, sign it in"].tap()
        see(find("linked"))
        let user = try await World.ask("pair/finish", ["secret": tv["secret"] as? String ?? ""])
        XCTAssertEqual(user["name"] as? String, "Alex")
        app.buttons["Done"].firstMatch.tap()
        see(app.staticTexts["Test TV"])
        app.navigationBars.buttons.firstMatch.tap()

        see(find("settings You")).tap()
        see(find("sign out"))
        picture("you")
        while !find("sign out").isHittable { app.swipeUp() }
        find("sign out").tap()
        see(find("address"))
    }
}
#endif

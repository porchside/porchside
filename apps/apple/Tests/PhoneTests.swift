#if os(iOS)
import XCTest

/// Uses the app on an iPhone or iPad with a real server. They run in this order.
@MainActor
final class PhoneTests: AppTests {
    func test1SigningIn() async throws {
        app.launchArguments = ["-address", ""]
        app.launch()
        try type(World.address, into: "address")
        picture("welcome")
        app.buttons["Find it"].tap()
        try type("Alex", into: "name")
        try type("wrong password", into: "password")
        app.buttons["Sign in"].tap()
        try see(find("problem"))
        try type(World.password, into: "password")
        app.buttons["Sign in"].tap()
        noThanks()
        try see(app.buttons["device Attic"], seconds: 40)
        try see(app.buttons["device Garden shed"])
        picture("devices")
    }

    func test2Files() async throws {
        try await openHome()
        app.buttons["device Attic"].tap()
        try see(find("use Files"))
        picture("device")
        find("use Files").tap()
        if !find("file Notes").waitForExistence(timeout: 12) {
            print("Look: Files didn't open")
            find("use Files").tap()
            if !find("file Notes").waitForExistence(timeout: 12) {
                print("Look: Files didn't open twice")
                app.navigationBars.buttons.firstMatch.tap()
                try see(app.buttons["Files on Attic"]).tap()
                print("Look: from the grid it is \(find("file Notes").waitForExistence(timeout: 12))")
            }
        }
        try see(find("file Notes"))
        picture("files")

        app.buttons["Add"].firstMatch.tap()
        try see(app.buttons["New folder"]).tap()
        try type("Seeds", into: "file name")
        app.buttons["Create folder"].tap()
        try see(find("file Seeds")).press(forDuration: 1)
        try see(app.buttons["Rename"]).tap()
        try type(" 2027", into: "file name")
        app.buttons["Rename"].firstMatch.tap()
        try see(find("file Seeds 2027")).press(forDuration: 1)
        try see(app.buttons["Delete"]).tap()
        try gone(app.buttons["Send to a device"])
        try see(app.buttons["Delete"]).tap()
        try gone(find("file Seeds 2027"))

        try see(find("file Notes")).tap()
        try see(find("file garden.txt")).press(forDuration: 1)
        try see(app.buttons["Send to a device"]).tap()
        try see(find("to Kitchen")).tap()
        try see(find("folder Pictures")).tap()
        try see(app.buttons["To Pictures"]).tap()
        try see(find("note"))
        try see(find("file garden.txt")).tap()
        try see(app.buttons["Done"].firstMatch)
        picture("text")
        app.buttons["Done"].firstMatch.tap()

        app.navigationBars.buttons.firstMatch.tap()
        try see(find("file Pictures")).tap()
        try see(find("file garden.txt"))
    }

    func test3Films() async throws {
        try await openHome()
        try go(to: "Movies")
        try see(find("film Paper Lanterns"))
        try see(find("show The Long Porch"))
        picture("movies")
        // One that it plays by itself, one with a sound that it doesn't know,
        // and one that has to be converted.
        for title in ["Paper Lanterns", "Night Garden", "Old Reel"] {
            try see(find("film \(title)")).tap()
            try await watch(from: 3)
            picture("film \(title)")
            app.coordinate(withNormalizedOffset: CGVector(dx: 0.5, dy: 0.2)).tap()
            try see(app.buttons["Forward 30 seconds"]).tap()
            try await watch(from: 31)
            if !app.buttons["Close"].exists { app.coordinate(withNormalizedOffset: CGVector(dx: 0.5, dy: 0.2)).tap() }
            try see(app.buttons["Close"]).tap()
            try gone(app.buttons["Close"])
        }
        // It remembers where someone was.
        try see(app.staticTexts["Carry on watching"])
        scroll(to: find("show The Long Porch"))
        try see(find("show The Long Porch")).tap()
        try see(find("film Episode 1"))
        picture("show")
    }

    func test4Terminal() async throws {
        try await openHome()
        app.buttons["device Attic"].tap()
        try see(find("use Terminal")).tap()
        let terminal = try see(find("terminal"))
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
        try see(find("use Terminal"))
    }

    func test5Screen() async throws {
        try await openHome()
        app.buttons["device Attic"].tap()
        try see(find("use Screen")).tap()
        try openScreen()
        try await Task.sleep(for: .seconds(3))
        app.buttons["Keyboard"].tap()
        app.typeText("touch /tmp/typed-by-an-iphone\n")
        try await Task.sleep(for: .seconds(2))
        picture("screen")
        app.buttons["Close"].firstMatch.tap()
        try see(find("use Screen"))
    }

    func test6Settings() async throws {
        try await openHome()
        try go(to: "Settings")
        try see(find("settings You"))
        picture("settings")
        scroll(to: find("licences"))
        try see(find("licences")).tap()
        try see(app.staticTexts.matching(NSPredicate(format: "label CONTAINS 'async-trait'")).firstMatch)
        app.navigationBars.buttons.firstMatch.tap()
        try see(find("settings People")).tap()
        try see(app.buttons["Add someone"]).tap()
        try type("Sam", into: "person name")
        try type("a long enough password", into: "first password")
        app.buttons["Add"].firstMatch.tap()
        try see(app.staticTexts["Sam"])
        picture("people")
        app.navigationBars.buttons.firstMatch.tap()

        try see(find("settings Phones and TVs")).tap()
        try see(app.buttons["Add a phone"]).tap()
        try see(find("squares"))
        picture("add a phone")
        app.buttons["Done"].firstMatch.tap()

        let tv = try await World.ask("pair", ["name": "Test TV"])
        try see(app.buttons["Add a TV"]).tap()
        try type(tv["code"] as? String ?? "", into: "tv code")
        app.buttons["Next"].tap()
        try see(app.buttons["Yes, sign it in"])
        picture("add a tv")
        app.buttons["Yes, sign it in"].tap()
        try see(find("linked"))
        let user = try await World.ask("pair/finish", ["secret": tv["secret"] as? String ?? ""])
        XCTAssertEqual(user["name"] as? String, "Alex")
        app.buttons["Done"].firstMatch.tap()
        try see(app.staticTexts["Test TV"])
        app.navigationBars.buttons.firstMatch.tap()

        try see(find("settings You")).tap()
        try see(find("sign out"))
        picture("you")
        scroll(to: find("sign out"))
        find("sign out").tap()
        try see(find("address"))
    }

    func test7OpeningALink() async throws {
        try await openLink("Alex")
        try see(app.buttons["device Attic"], seconds: 40)
    }
}
#endif

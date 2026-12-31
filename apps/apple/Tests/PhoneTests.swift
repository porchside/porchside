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
        try ready(app.buttons["Find it"]).tap()
        try type("Alex", into: "name")
        try type("wrong password", into: "password")
        try ready(app.buttons["Sign in"]).tap()
        try see(find("problem"))
        try type(World.password, into: "password")
        try ready(app.buttons["Sign in"]).tap()
        noThanks()
        try see(app.buttons["device Attic"], seconds: 40)
        try see(app.buttons["device Garden shed"])
        picture("devices")
    }

    func test2Files() async throws {
        try await openHome()
        try open("device Attic")
        try see(find("use Files"))
        picture("device")
        try open("use Files")
        try see(find("file Notes"))
        picture("files")

        try ready(app.buttons["Add"].firstMatch).tap()
        try ready(app.buttons["New folder"]).tap()
        try type("Seeds", into: "file name")
        try ready(app.buttons["Create folder"]).tap()
        try ready(find("file Seeds")).press(forDuration: 1)
        try ready(app.buttons["Rename"]).tap()
        try type(" 2027", into: "file name")
        try ready(app.buttons["Rename"].firstMatch).tap()
        try ready(find("file Seeds 2027")).press(forDuration: 1)
        try ready(app.buttons["Delete"]).tap()
        try gone(app.buttons["Send to a device"])
        try ready(app.buttons["Delete"]).tap()
        try gone(find("file Seeds 2027"))

        try open("file Notes")
        try ready(find("file garden.txt")).press(forDuration: 1)
        try ready(app.buttons["Send to a device"]).tap()
        try ready(find("to Kitchen")).tap()
        try ready(find("folder Pictures")).tap()
        try ready(app.buttons["To Pictures"]).tap()
        try see(find("note"))
        try ready(find("file garden.txt")).tap()
        // iOS shows the file, with a word or a cross to close it.
        let close = app.buttons.matching(NSPredicate(format: "label MATCHES[c] 'done|close|xmark'")).firstMatch
        try see(close)
        picture("text")
        try leave(with: close, backTo: find("file garden.txt"))

        try ready(app.navigationBars.buttons["BackButton"].firstMatch).tap()
        try open("file Pictures")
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
            try open("film \(title)")
            try await watch(from: 3)
            picture("film \(title)")
            try await tapInFilm("Forward 30 seconds") { (saidSecond ?? 0) > 31 }
            try await watch(from: 31)
            try await tapInFilm("Close") { !isInFilm }
        }
        // It remembers where someone was.
        try see(app.staticTexts["Carry on watching"])
        scroll(to: find("show The Long Porch"))
        try open("show The Long Porch")
        try see(find("film Episode 1"))
        picture("show")
    }

    func test4Terminal() async throws {
        try await openHome()
        try open("device Attic")
        try open("use Terminal")
        let terminal = try see(find("terminal"))
        let shown = { terminal.value as? String ?? "" }
        try await until("there is a prompt") { shown().contains("$") || shown().contains("%") }
        app.typeText("echo sum-$((40 + 2))\n")
        try await until("the sum is there") { shown().contains("sum-42") }
        try ready(app.buttons["Ctrl"]).tap()
        app.typeText("l")
        try await until("the terminal is empty") { !shown().contains("sum-42") }
        app.typeText("ls\n")
        try await until("the folders are there") { shown().contains("Notes") }
        picture("terminal")
        try ready(app.buttons["Close"].firstMatch).tap()
        try see(find("use Terminal"))
    }

    func test5Screen() async throws {
        try await openHome()
        try open("device Attic")
        try open("use Screen")
        try openScreen()
        try await Task.sleep(for: .seconds(3))
        try openKeyboard()
        app.typeText("touch /tmp/typed-by-an-iphone\n")
        try await Task.sleep(for: .seconds(2))
        picture("screen")
        try ready(app.buttons["Close"].firstMatch).tap()
        try see(find("use Screen"))
    }

    func test6Settings() async throws {
        try await openHome()
        try go(to: "Settings")
        try see(find("settings You"))
        picture("settings")
        scroll(to: find("licences"))
        try open("licences")
        try see(app.staticTexts.matching(NSPredicate(format: "label CONTAINS 'async-trait'")).firstMatch)
        try ready(app.navigationBars.buttons.firstMatch).tap()
        try open("settings People")
        try ready(app.buttons["Add someone"]).tap()
        try type("Sam", into: "person name")
        try type("a long enough password", into: "first password")
        try ready(app.buttons["Add"].firstMatch).tap()
        try gone(find("first password"))
        try see(app.staticTexts["Sam"])
        picture("people")
        try ready(app.navigationBars.buttons.firstMatch).tap()

        try ready(find("settings Phones and TVs")).tap()
        try ready(app.buttons["Add a phone"]).tap()
        try see(find("squares"))
        picture("add a phone")
        try ready(app.buttons["Done"].firstMatch).tap()

        let tv = try await World.ask("pair", ["name": "Test TV"])
        try ready(app.buttons["Add a TV"]).tap()
        try type(tv["code"] as? String ?? "", into: "tv code")
        try ready(app.buttons["Next"]).tap()
        try see(app.buttons["Yes, sign it in"])
        picture("add a tv")
        try ready(app.buttons["Yes, sign it in"]).tap()
        try see(find("linked"))
        let user = try await World.ask("pair/finish", ["secret": tv["secret"] as? String ?? ""])
        XCTAssertEqual(user["name"] as? String, "Alex")
        try ready(app.buttons["Done"].firstMatch).tap()
        try see(app.staticTexts["Test TV"])
        try ready(app.navigationBars.buttons.firstMatch).tap()

        try ready(find("settings You")).tap()
        try see(find("sign out"))
        picture("you")
        scroll(to: find("sign out"))
        try ready(find("sign out")).tap()
        try see(find("address"))
    }

    func test7OpeningALink() async throws {
        try await openLink("Alex")
        try see(app.buttons["device Attic"], seconds: 40)
    }
}
#endif

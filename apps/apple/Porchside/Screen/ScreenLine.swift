import PorchsideCore
import SwiftUI

/// The screen of a device while someone uses it.
@Observable
final class ScreenLine {
    enum Stage {
        case looking, asking, opening, open, ended
    }

    private(set) var stage = Stage.looking
    private(set) var problem = ""
    private(set) var ways: ScreenWays?
    var way: ScreenWay?
    var username = ""
    var password = ""
    private(set) var touchpad = false
    /// The keys that someone holds with the row of keys below the screen.
    private(set) var held: [String] = []

    let core = Screen(windowWidth: 1, windowHeight: 1)
    let fingers: Fingers
    let device: Device
    /// What draws it.
    @ObservationIgnored weak var surface: ScreenView?
    @ObservationIgnored private let home: Home
    @ObservationIgnored private var live: Live?
    @ObservationIgnored private var work: Task<Void, Never>?
    @ObservationIgnored private let painter = Painter()
    @ObservationIgnored private var isLeft = false

    private var server: Server { home.server }

    init(home: Home, device: Device) {
        self.home = home
        self.device = device
        fingers = Fingers(screen: core)
        #if os(tvOS)
        touchpad = true
        fingers.setTouchpad(on: true)
        #endif
    }

    // Opening

    func look() async {
        (stage, problem) = (.looking, "")
        do {
            let found = try await server.screenWays(id: device.id)
            // Someone may have closed the page by now.
            guard !isLeft else { return }
            ways = found
            if username.isEmpty { username = found.username }
            way = found.ways.first
            if found.ways.count == 1, way?.needs == .nothing { return open() }
        } catch {
            problem = error.words
        }
        stage = .asking
    }

    func open() {
        guard let way, let live = Live(server.screenAddress(id: device.id, port: way.port), headers: server.liveHeaders()) else { return }
        close()
        (stage, problem) = (.opening, "")
        self.live = live
        let needsName = way.needs == .account
        live.send(core.signInMessage(username: needsName ? username : "", password: way.needs == .nothing ? "" : password))
        work = Task { [weak self] in
            await live.follow { news in await self?.hear(news) }
        }
    }

    private func hear(_ news: Live.News) async {
        switch news {
        case .open: break
        case let .data(data):
            if let picture = await painter.draw(core.parts(data: data)) { surface?.show(picture) }
            live?.send(core.drawnMessage())
        case let .text(text):
            switch core.hear(message: text) {
            case let .size(width, height):
                await painter.begin(width: Int(width), height: Int(height))
                password = ""
                stage = .open
                surface?.place()
            case let .pointer(x, y, picture):
                surface?.show(pointer: UIImage(data: picture), at: CGPoint(x: Double(x), y: Double(y)))
            case let .copied(text):
                #if os(iOS)
                UIPasteboard.general.string = text
                lastCopied = UIPasteboard.general.changeCount
                #endif
            case let .ended(reason, signIn):
                end(reason, asks: signIn)
            case .unknown:
                break
            }
        case .closed:
            guard !Task.isCancelled, stage == .open || stage == .opening else { return }
            end(stage == .open ? "The connection was lost." : "The screen couldn't be opened.", asks: false)
        }
    }

    private func end(_ reason: String, asks: Bool) {
        (problem, stage, password, held) = (reason, asks ? .asking : .ended, "", [])
        surface?.forget()
        live?.close()
    }

    func leave() {
        isLeft = true
        close()
    }

    /// Lets go of everything that someone holds, here and there.
    func letGo() {
        send(core.letGo())
        held = []
    }

    func close() {
        letGo()
        work?.cancel()
        live?.close()
        live = nil
    }

    // What someone does

    func send(_ messages: [String]) {
        for message in messages { live?.send(message) }
        surface?.place()
    }

    func toggleTouchpad() {
        touchpad.toggle()
        fingers.setTouchpad(on: touchpad)
        surface?.place()
    }

    func press(_ keys: Key...) {
        send(core.shortcut(keys: keys))
        release()
    }

    static let modifiers = ["Ctrl": Key(code: "ControlLeft", key: "Control"), "Alt": Key(code: "AltLeft", key: "Alt"), "Win": Key(code: "MetaLeft", key: "Meta"), "Cmd": Key(code: "MetaLeft", key: "Meta")]

    var holds: [String] { ["Ctrl", "Alt", device.os == "macos" ? "Cmd" : "Win"] }

    func hold(_ name: String) {
        guard let key = Self.modifiers[name] else { return }
        let isHeld = held.contains(name)
        if isHeld { held.removeAll { $0 == name } } else { held.append(name) }
        send([core.key(key: key, down: !isHeld)])
    }

    private func release() {
        for name in held { hold(name) }
    }

    func type(_ text: String) {
        if text == "\n" { return press(Key(code: "Enter", key: "Enter")) }
        // With Ctrl or the like, it is a shortcut and not a letter.
        if !held.isEmpty, let key = keyForLetter(letter: text) { return press(key) }
        send([core.typeMessage(text: text)])
    }

    #if os(iOS)
    @ObservationIgnored private var lastCopied = UIPasteboard.general.changeCount

    /// Sends what was copied here, and then pastes it there.
    func paste() {
        guard bring() else { return }
        let isMac = device.os == "macos"
        press(Key(code: isMac ? "MetaLeft" : "ControlLeft", key: isMac ? "Meta" : "Control"), Key(code: "KeyV", key: "v"))
    }

    /// Phones ask before an app may read this, so it only happens if something
    /// new was copied.
    func bringCopied() {
        guard UIPasteboard.general.changeCount != lastCopied, UIPasteboard.general.hasStrings else { return }
        lastCopied = UIPasteboard.general.changeCount
        _ = bring()
    }

    private func bring() -> Bool {
        guard let text = UIPasteboard.general.string else { return true }
        guard let message = core.copyMessage(text: text) else {
            home.say("This is too much text for \(device.name). Send it as a file instead.", isBad: true)
            return false
        }
        send([message])
        return true
    }
    #endif
}

/// Puts the parts of a screen together, away from the main thread.
private actor Painter {
    private var sheet: CGContext?

    func begin(width: Int, height: Int) {
        guard width != sheet?.width || height != sheet?.height else { return }
        sheet = CGContext(
            data: nil, width: width, height: height, bitsPerComponent: 8, bytesPerRow: 0,
            space: CGColorSpace(name: CGColorSpace.sRGB)!,
            bitmapInfo: CGImageAlphaInfo.noneSkipFirst.rawValue | CGBitmapInfo.byteOrder32Little.rawValue
        )
    }

    func draw(_ parts: [ScreenPart]) -> CGImage? {
        guard let sheet else { return nil }
        for part in parts {
            guard let source = CGImageSourceCreateWithData(part.picture as CFData, nil),
                  let picture = CGImageSourceCreateImageAtIndex(source, 0, nil)
            else { continue }
            // Zero is at the bottom here.
            let bottom = sheet.height - Int(part.y) - Int(part.height)
            sheet.draw(picture, in: CGRect(x: Int(part.x), y: bottom, width: Int(part.width), height: Int(part.height)))
        }
        return sheet.makeImage()
    }
}

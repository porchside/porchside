import PorchsideCore
import SwiftUI

struct ScreenSurface: UIViewRepresentable {
    let line: ScreenLine
    var onRemote: () -> Void = {}

    func makeUIView(context: Context) -> ScreenView {
        let view = ScreenView(line: line)
        view.onRemote = onRemote
        line.surface = view
        return view
    }

    func updateUIView(_ view: ScreenView, context: Context) {}
}

/// Shows the screen, and listens to fingers, mice, keyboards and remotes.
final class ScreenView: UIView {
    var onRemote: () -> Void = {}
    private let line: ScreenLine
    private let screen = CALayer()
    private let pointer = CALayer()
    private var pointerSpot = CGPoint.zero
    private var pointerSize = CGSize.zero
    private var holding: Task<Void, Never>?

    init(line: ScreenLine) {
        self.line = line
        super.init(frame: .zero)
        backgroundColor = .black
        clipsToBounds = true
        screen.minificationFilter = .trilinear
        layer.addSublayer(screen)
        layer.addSublayer(pointer)
        isAccessibilityElement = true
        accessibilityLabel = "The screen of \(line.device.name)"
        accessibilityIdentifier = "screen"
        accessibilityTraits = .allowsDirectInteraction
        show(pointer: nil, at: .zero)
        #if os(iOS)
        isMultipleTouchEnabled = true
        addGestureRecognizer(UIHoverGestureRecognizer(target: self, action: #selector(hovered)))
        let wheel = UIPanGestureRecognizer(target: self, action: #selector(turned))
        wheel.allowedScrollTypesMask = .all
        wheel.allowedTouchTypes = []
        addGestureRecognizer(wheel)
        #endif
    }

    required init?(coder: NSCoder) { nil }

    override var canBecomeFirstResponder: Bool { true }
    #if os(tvOS)
    override var canBecomeFocused: Bool { true }

    override func didUpdateFocus(in context: UIFocusUpdateContext, with coordinator: UIFocusAnimationCoordinator) {
        if isFocused { becomeFirstResponder() }
    }
    #endif

    // Drawing

    func show(_ picture: CGImage) {
        still { screen.contents = picture }
        // It may have another size than the last one.
        place()
    }

    /// Without a picture, it is an arrow.
    func show(pointer picture: UIImage?, at spot: CGPoint) {
        let shown = picture ?? Self.arrow
        pointerSpot = picture == nil ? CGPoint(x: 2, y: 2) : spot
        pointerSize = shown.size
        still { pointer.contents = shown.cgImage }
        place()
    }

    func forget() {
        still { screen.contents = nil }
    }

    /// Moves everything to where it belongs now.
    func place() {
        let frame = line.core.frame(), at = line.core.pointer()
        still {
            if let picture = screen.contents {
                let image = picture as! CGImage
                screen.frame = CGRect(x: frame.x, y: frame.y, width: Double(image.width) * frame.scale, height: Double(image.height) * frame.scale)
            }
            // A finger covers what it points at, so there is no need for this.
            pointer.isHidden = line.stage != .open || !line.touchpad
            let scale = max(frame.scale, 0.75)
            pointer.frame = CGRect(
                x: frame.x + at.x * frame.scale - pointerSpot.x * scale, y: frame.y + at.y * frame.scale - pointerSpot.y * scale,
                width: pointerSize.width * scale, height: pointerSize.height * scale
            )
        }
    }

    private func still(_ work: () -> Void) {
        CATransaction.begin()
        CATransaction.setDisableActions(true)
        work()
        CATransaction.commit()
    }

    override func layoutSubviews() {
        super.layoutSubviews()
        line.core.setWindow(width: bounds.width, height: bounds.height)
        place()
    }

    private static let arrow: UIImage = {
        #if os(tvOS)
        let size: CGFloat = 44
        #else
        let size: CGFloat = 26
        #endif
        return UIGraphicsImageRenderer(size: CGSize(width: size, height: size)).image { _ in
            let path = UIBezierPath()
            for (number, point) in [(3, 2), (10.5, 21), (13.1, 13.1), (21, 10.5)].map({ CGPoint(x: $0.0 * size / 24, y: $0.1 * size / 24) }).enumerated() {
                number == 0 ? path.move(to: point) : path.addLine(to: point)
            }
            path.close()
            path.lineWidth = size / 14
            path.lineJoinStyle = .round
            UIColor.white.setStroke()
            UIColor.black.setFill()
            path.stroke()
            path.fill()
        }
    }()

    // Fingers

    private func number(_ touch: UITouch) -> Int64 { Int64(truncatingIfNeeded: ObjectIdentifier(touch).hashValue) }

    override func touchesBegan(_ touches: Set<UITouch>, with event: UIEvent?) {
        for touch in touches {
            let point = touch.location(in: self)
            #if os(iOS)
            if touch.type == .indirectPointer {
                becomeFirstResponder()
                line.send(line.core.pointAt(x: point.x, y: point.y, buttons: buttons(event)))
                continue
            }
            #endif
            holding?.cancel()
            guard line.fingers.down(finger: number(touch), x: point.x, y: point.y) else { continue }
            #if os(iOS)
            holding = Task {
                try? await Task.sleep(for: .milliseconds(450))
                if !Task.isCancelled, line.fingers.hold() { UIImpactFeedbackGenerator(style: .medium).impactOccurred() }
            }
            #endif
        }
    }

    override func touchesMoved(_ touches: Set<UITouch>, with event: UIEvent?) {
        for touch in touches {
            let point = touch.location(in: self)
            #if os(iOS)
            if touch.type == .indirectPointer {
                line.send(line.core.pointAt(x: point.x, y: point.y, buttons: buttons(event)))
                continue
            }
            #endif
            line.send(line.fingers.moved(finger: number(touch), x: point.x, y: point.y))
        }
    }

    override func touchesEnded(_ touches: Set<UITouch>, with event: UIEvent?) {
        for touch in touches {
            #if os(iOS)
            if touch.type == .indirectPointer {
                line.send(line.core.press(buttons: 0))
                continue
            }
            line.send(line.fingers.up(finger: number(touch)))
            #else
            // The remote clicks when it is pressed, not when it is touched.
            line.send(line.fingers.cancel(finger: number(touch)))
            #endif
        }
        holding?.cancel()
    }

    override func touchesCancelled(_ touches: Set<UITouch>, with event: UIEvent?) {
        for touch in touches { line.send(line.fingers.cancel(finger: number(touch))) }
        line.send(line.core.press(buttons: 0))
        holding?.cancel()
    }

    #if os(iOS)
    private func buttons(_ event: UIEvent?) -> UInt8 {
        event?.buttonMask.contains(.secondary) == true ? 4 : 1
    }

    @objc private func hovered(_ gesture: UIHoverGestureRecognizer) {
        guard gesture.state == .changed else { return }
        let point = gesture.location(in: self)
        line.send(line.core.pointAt(x: point.x, y: point.y, buttons: 0))
    }

    @objc private func turned(_ gesture: UIPanGestureRecognizer) {
        let moved = gesture.translation(in: self)
        gesture.setTranslation(.zero, in: self)
        line.send(line.core.scroll(x: -moved.x, y: -moved.y))
    }
    #endif

    // Keyboards and remotes

    override func pressesBegan(_ presses: Set<UIPress>, with event: UIPressesEvent?) {
        let others = presses.filter { !follow($0, isDown: true) }
        if !others.isEmpty { super.pressesBegan(others, with: event) }
    }

    override func pressesEnded(_ presses: Set<UIPress>, with event: UIPressesEvent?) {
        let others = presses.filter { !follow($0, isDown: false) }
        if !others.isEmpty { super.pressesEnded(others, with: event) }
    }

    override func pressesCancelled(_ presses: Set<UIPress>, with event: UIPressesEvent?) {
        line.letGo()
        super.pressesCancelled(presses, with: event)
    }

    private func follow(_ press: UIPress, isDown: Bool) -> Bool {
        guard line.stage == .open else { return false }
        if let key = press.key {
            guard let code = KeyNames.code(key.keyCode) else { return false }
            #if os(iOS)
            // What was copied here has to be there first.
            if isDown, key.keyCode == .keyboardV, key.modifierFlags.contains(.command) { line.bringCopied() }
            #endif
            let letter = KeyNames.name(key.keyCode) ?? (key.modifierFlags.contains(.command) ? key.charactersIgnoringModifiers : key.characters)
            let there = translateKey(key: Key(code: code, key: letter), ownIsMac: true, deviceOs: line.device.os)
            line.send([line.core.key(key: there, down: isDown)])
            return true
        }
        #if os(tvOS)
        switch press.type {
        case .select:
            line.send(line.core.press(buttons: isDown ? 1 : 0))
            return true
        case .playPause:
            if isDown { onRemote() }
            return true
        case .upArrow, .downArrow, .leftArrow, .rightArrow:
            // Older remotes and the edges of newer ones.
            if isDown {
                let step = 24.0
                let x = press.type == .leftArrow ? -step : press.type == .rightArrow ? step : 0
                let y = press.type == .upArrow ? -step : press.type == .downArrow ? step : 0
                line.send(line.core.moveBy(x: x, y: y, buttons: 0))
            }
            return true
        default: return false
        }
        #else
        return false
        #endif
    }
}

#if os(iOS)
extension ScreenView: UIKeyInput {
    var hasText: Bool { true }
    func insertText(_ text: String) { line.type(text) }
    func deleteBackward() { line.press(Key(code: "Backspace", key: "Backspace")) }

    var autocorrectionType: UITextAutocorrectionType { get { .no } set {} }
    var autocapitalizationType: UITextAutocapitalizationType { get { .none } set {} }
    var spellCheckingType: UITextSpellCheckingType { get { .no } set {} }
    var smartQuotesType: UITextSmartQuotesType { get { .no } set {} }
    var smartDashesType: UITextSmartDashesType { get { .no } set {} }
    var keyboardAppearance: UIKeyboardAppearance { get { .dark } set {} }
}
#endif

/// Keyboards count their keys, but the server knows them by the names that
/// browsers use.
enum KeyNames {
    static func code(_ usage: UIKeyboardHIDUsage) -> String? {
        let number = usage.rawValue
        switch number {
        case 4 ... 29: return "Key\(Character(UnicodeScalar(UInt8(65 + number - 4))))"
        case 30 ... 38: return "Digit\(number - 29)"
        case 39: return "Digit0"
        case 58 ... 69: return "F\(number - 57)"
        case 89 ... 97: return "Numpad\(number - 88)"
        case 98: return "Numpad0"
        default: return codes[number]
        }
    }

    /// For keys that don't type a letter.
    static func name(_ usage: UIKeyboardHIDUsage) -> String? {
        let number = usage.rawValue
        if (58 ... 69).contains(number) { return "F\(number - 57)" }
        if number == 44 { return " " }
        if number == 88 { return "Enter" }
        if let modifier = codes[number], number >= 224 { return modifier.replacing("Left", with: "").replacing("Right", with: "") }
        return (40 ... 43).contains(number) || (73 ... 82).contains(number) || number == 57 ? codes[number] : nil
    }

    private static let codes: [Int: String] = [
        40: "Enter", 41: "Escape", 42: "Backspace", 43: "Tab", 44: "Space", 45: "Minus", 46: "Equal", 47: "BracketLeft",
        48: "BracketRight", 49: "Backslash", 50: "Backslash", 51: "Semicolon", 52: "Quote", 53: "Backquote", 54: "Comma",
        55: "Period", 56: "Slash", 57: "CapsLock", 73: "Insert", 74: "Home", 75: "PageUp", 76: "Delete", 77: "End",
        78: "PageDown", 79: "ArrowRight", 80: "ArrowLeft", 81: "ArrowDown", 82: "ArrowUp", 84: "NumpadDivide",
        85: "NumpadMultiply", 86: "NumpadSubtract", 87: "NumpadAdd", 88: "NumpadEnter", 99: "NumpadDecimal",
        100: "IntlBackslash", 224: "ControlLeft", 225: "ShiftLeft", 226: "AltLeft", 227: "MetaLeft", 228: "ControlRight",
        229: "ShiftRight", 230: "AltRight", 231: "MetaRight",
    ]
}

import PorchsideCore
import SwiftUI

/// Draws the letters, and listens to keyboards and fingers.
struct TerminalSurface: UIViewRepresentable {
    let line: TerminalLine
    /// So that it is drawn again when there is something new.
    let version: Int
    let isOpen: Bool

    func makeUIView(context: Context) -> TerminalView { TerminalView(line: line) }

    func updateUIView(_ view: TerminalView, context: Context) {
        view.refresh(isOpen: isOpen)
    }
}

final class TerminalView: UIView {
    private let line: TerminalLine
    private let fonts: [UIFont]
    private let cell: CGSize
    private let rise: CGFloat
    private var wasOpen = false
    private var repeating: Task<Void, Never>?
    #if os(iOS)
    private var chosen: (from: Cursor, to: Cursor)?
    private var dragged: CGFloat = 0
    private lazy var menu = UIEditMenuInteraction(delegate: self)
    #endif

    init(line: TerminalLine) {
        self.line = line
        #if os(tvOS)
        let size: CGFloat = 26
        #else
        let size: CGFloat = UIDevice.current.userInterfaceIdiom == .pad ? 15 : 13
        #endif
        let plain = UIFont.monospacedSystemFont(ofSize: size, weight: .regular)
        let bold = UIFont.monospacedSystemFont(ofSize: size, weight: .bold)
        let slant = { (font: UIFont) in
            font.fontDescriptor.withSymbolicTraits(font.fontDescriptor.symbolicTraits.union(.traitItalic)).map { UIFont(descriptor: $0, size: size) } ?? font
        }
        fonts = [plain, bold, slant(plain), slant(bold)]
        cell = CGSize(width: ("W" as NSString).size(withAttributes: [.font: plain]).width, height: (plain.lineHeight * 1.12).rounded(.up))
        rise = (cell.height - plain.lineHeight) / 2
        super.init(frame: .zero)
        backgroundColor = .clear
        contentMode = .redraw
        isAccessibilityElement = true
        accessibilityIdentifier = "terminal"
        accessibilityLabel = "Terminal"
        accessibilityTraits = .updatesFrequently
        #if os(iOS)
        let tap = UITapGestureRecognizer(target: self, action: #selector(tapped))
        let pan = UIPanGestureRecognizer(target: self, action: #selector(panned))
        pan.allowedScrollTypesMask = .all
        let press = UILongPressGestureRecognizer(target: self, action: #selector(pressed))
        for gesture in [tap, pan, press] { addGestureRecognizer(gesture) }
        addInteraction(menu)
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

    func refresh(isOpen: Bool) {
        setNeedsDisplay()
        if isOpen, !wasOpen { becomeFirstResponder() }
        wasOpen = isOpen
    }

    /// What someone who can't see it hears, and what tests read.
    override var accessibilityValue: String? {
        get { line.core.sheet().rows.map { $0.runs.map(\.text).joined() }.joined(separator: "\n").trimmingCharacters(in: .whitespacesAndNewlines) }
        set {}
    }

    override func layoutSubviews() {
        super.layoutSubviews()
        let columns = Int(bounds.width / cell.width), rows = Int(bounds.height / cell.height)
        guard columns > 1, rows > 1 else { return }
        // Not while SwiftUI is still laying out what shows this.
        Task { line.fit(columns: UInt16(min(columns, 500)), rows: UInt16(min(rows, 300))) }
    }

    override func draw(_ rect: CGRect) {
        guard let context = UIGraphicsGetCurrentContext() else { return }
        let sheet = line.core.sheet()
        let place = { (column: UInt16, row: Int, columns: UInt16) in
            CGRect(x: CGFloat(column) * self.cell.width, y: CGFloat(row) * self.cell.height, width: CGFloat(columns) * self.cell.width, height: self.cell.height)
        }
        for (number, row) in sheet.rows.enumerated() {
            for run in row.runs {
                let box = place(run.column, number, run.columns)
                if let paper = run.paper {
                    context.setFillColor(UIColor(number: paper).cgColor)
                    context.fill(box)
                }
                var look: [NSAttributedString.Key: Any] = [
                    .font: fonts[(run.bold ? 1 : 0) + (run.italic ? 2 : 0)], .foregroundColor: UIColor(number: run.ink), .ligature: 0,
                ]
                if run.underline { look[.underlineStyle] = NSUnderlineStyle.single.rawValue }
                (run.text as NSString).draw(at: CGPoint(x: box.minX, y: box.minY + rise), withAttributes: look)
            }
        }
        #if os(iOS)
        if let chosen {
            let (first, last) = Self.sort(chosen.from, chosen.to)
            context.setFillColor(UIColor(.leaf).withAlphaComponent(0.4).cgColor)
            for row in first.row ... last.row {
                let from = row == first.row ? first.column : 0
                let to = row == last.row ? last.column + 1 : UInt16(bounds.width / cell.width)
                if to > from { context.fill(place(from, Int(row), to - from)) }
            }
        }
        #endif
        if let cursor = sheet.cursor {
            context.setFillColor(UIColor(.lamp).withAlphaComponent(isFirstResponder ? 0.65 : 0.3).cgColor)
            context.fill(place(cursor.column, Int(cursor.row), 1))
        }
    }

    // Keyboards

    private static let keys: [UIKeyboardHIDUsage: TerminalKey] = [
        .keyboardReturnOrEnter: .enter, .keypadEnter: .enter, .keyboardTab: .tab, .keyboardEscape: .escape,
        .keyboardDeleteOrBackspace: .backspace, .keyboardDeleteForward: .delete, .keyboardInsert: .insert,
        .keyboardUpArrow: .up, .keyboardDownArrow: .down, .keyboardLeftArrow: .left, .keyboardRightArrow: .right,
        .keyboardHome: .home, .keyboardEnd: .end, .keyboardPageUp: .pageUp, .keyboardPageDown: .pageDown,
    ]

    override func pressesBegan(_ presses: Set<UIPress>, with event: UIPressesEvent?) {
        var others = presses
        for press in presses {
            guard let key = press.key, let work = work(for: key) else { continue }
            others.remove(press)
            work()
            repeating?.cancel()
            repeating = Task {
                try? await Task.sleep(for: .milliseconds(420))
                while !Task.isCancelled {
                    work()
                    try? await Task.sleep(for: .milliseconds(45))
                }
            }
        }
        if !others.isEmpty { super.pressesBegan(others, with: event) }
    }

    override func pressesEnded(_ presses: Set<UIPress>, with event: UIPressesEvent?) {
        repeating?.cancel()
        super.pressesEnded(presses, with: event)
    }

    override func pressesCancelled(_ presses: Set<UIPress>, with event: UIPressesEvent?) {
        repeating?.cancel()
        super.pressesCancelled(presses, with: event)
    }

    private func work(for key: UIKey) -> (() -> Void)? {
        let flags = key.modifierFlags
        // Command belongs to the app and the system, for example to paste.
        guard !flags.contains(.command) else { return nil }
        let held = Held(shift: flags.contains(.shift), alt: flags.contains(.alternate), control: flags.contains(.control))
        if let special = Self.keys[key.keyCode] {
            return { [line] in line.press(special, with: held) }
        }
        let letters = key.charactersIgnoringModifiers
        if held.control || held.alt, letters.count == 1 {
            // Option also types letters such as @ on many keyboards.
            if held.alt, !held.control, key.characters != letters { return nil }
            return { [line] in line.type(letters, with: held) }
        }
        #if os(tvOS)
        let typed = key.characters
        return typed.isEmpty ? nil : { [line] in line.type(typed, with: Held(shift: false, alt: false, control: false)) }
        #else
        return nil
        #endif
    }

    #if os(iOS)
    // Fingers

    private func cursor(at point: CGPoint) -> Cursor {
        let row = max(0, min(point.y, bounds.height - 1)) / cell.height
        let column = max(0, min(point.x, bounds.width - 1)) / cell.width
        return Cursor(row: UInt16(row), column: UInt16(column))
    }

    private static func sort(_ one: Cursor, _ other: Cursor) -> (Cursor, Cursor) {
        (one.row, one.column) <= (other.row, other.column) ? (one, other) : (other, one)
    }

    @objc private func tapped() {
        if chosen != nil {
            chosen = nil
            setNeedsDisplay()
        } else {
            becomeFirstResponder()
        }
    }

    @objc private func panned(_ gesture: UIPanGestureRecognizer) {
        if gesture.state == .began { dragged = 0 }
        dragged += gesture.translation(in: self).y
        gesture.setTranslation(.zero, in: self)
        let rows = Int32(dragged / cell.height)
        guard rows != 0 else { return }
        dragged -= CGFloat(rows) * cell.height
        chosen = nil
        let place = cursor(at: gesture.location(in: self))
        // Pulling down shows what was before.
        line.scroll(rows: rows, column: place.column, row: place.row)
        setNeedsDisplay()
    }

    @objc private func pressed(_ gesture: UILongPressGestureRecognizer) {
        let point = gesture.location(in: self)
        let place = cursor(at: point)
        switch gesture.state {
        case .began:
            let word = line.core.wordAt(place: place)
            chosen = word.count == 2 ? (word[0], word[1]) : (place, place)
            UIImpactFeedbackGenerator(style: .light).impactOccurred()
        case .changed:
            chosen?.to = place
        case .ended:
            menu.presentEditMenu(with: UIEditMenuConfiguration(identifier: nil, sourcePoint: point))
        default:
            break
        }
        setNeedsDisplay()
    }

    override func canPerformAction(_ action: Selector, withSender sender: Any?) -> Bool {
        switch action {
        case #selector(copy(_:)): chosen != nil
        case #selector(paste(_:)): UIPasteboard.general.hasStrings
        default: false
        }
    }

    override func copy(_ sender: Any?) {
        guard let chosen else { return }
        let (from, to) = Self.sort(chosen.from, chosen.to)
        UIPasteboard.general.string = line.core.textBetween(from: from, to: to)
        self.chosen = nil
        setNeedsDisplay()
    }

    override func paste(_ sender: Any?) {
        if let text = UIPasteboard.general.string { line.paste(text) }
    }
    #endif
}

#if os(iOS)
extension TerminalView: UIEditMenuInteractionDelegate {}

extension TerminalView: UIKeyInput {
    var hasText: Bool { true }

    func insertText(_ text: String) {
        if text == "\n" { line.press(.enter) } else if text == "\t" { line.press(.tab) } else { line.type(text) }
    }

    func deleteBackward() { line.press(.backspace) }

    // Nothing may change what someone types.
    var autocorrectionType: UITextAutocorrectionType { get { .no } set {} }
    var autocapitalizationType: UITextAutocapitalizationType { get { .none } set {} }
    var spellCheckingType: UITextSpellCheckingType { get { .no } set {} }
    var smartQuotesType: UITextSmartQuotesType { get { .no } set {} }
    var smartDashesType: UITextSmartDashesType { get { .no } set {} }
    var smartInsertDeleteType: UITextSmartInsertDeleteType { get { .no } set {} }
    var keyboardAppearance: UIKeyboardAppearance { get { .dark } set {} }
}
#endif

extension UIColor {
    convenience init(number: UInt32) {
        self.init(
            red: CGFloat(number >> 16 & 255) / 255, green: CGFloat(number >> 8 & 255) / 255, blue: CGFloat(number & 255) / 255, alpha: 1
        )
    }
}

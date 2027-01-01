import SwiftUI

extension Font {
    /// The letters of the website's headings.
    static func heading(_ size: CGFloat, as style: Font.TextStyle = .title2) -> Font {
        .custom("BricolageGrotesque-Bold", size: size, relativeTo: style)
    }

    #if os(tvOS)
    static let pageTitle = heading(62, as: .title)
    static let sectionTitle = heading(38, as: .title3)
    static let cardTitle = heading(31, as: .headline)
    static let fileName = heading(26, as: .subheadline)
    #else
    static let pageTitle = heading(30, as: .title)
    static let sectionTitle = heading(21, as: .title3)
    static let cardTitle = heading(17, as: .headline)
    static let fileName = heading(14, as: .subheadline)
    #endif
}

/// Distances that fit a phone in the hand or a TV across the room.
enum Space {
    #if os(tvOS)
    static let gap: CGFloat = 40
    static let round: CGFloat = 24
    static let inset: CGFloat = 28
    #else
    static let gap: CGFloat = 14
    static let round: CGFloat = 20
    static let inset: CGFloat = 14
    #endif
}

extension View {
    /// A sheet of paper that things lie on.
    func card(round: CGFloat = Space.round) -> some View {
        background(.surface)
            .clipShape(.rect(cornerRadius: round))
            .overlay { RoundedRectangle(cornerRadius: round).strokeBorder(.hairline) }
    }

    /// Lists with the app's own colours.
    func plainList() -> some View {
        #if os(tvOS)
        self
        #else
        scrollContentBackground(.hidden).background(.ground)
        #endif
    }

    /// Colours the buttons. On a TV they would be pale on pale, and there the one that is chosen has to stand out.
    func accent(_ colour: Color) -> some View {
        #if os(tvOS)
        self
        #else
        tint(colour)
        #endif
    }

    /// Lets go of what only phones have.
    func smallTitle() -> some View {
        #if os(tvOS)
        self
        #else
        navigationBarTitleDisplayMode(.inline)
        #endif
    }
}

/// The one thing to do on a page.
struct MainButton: ButtonStyle {
    @Environment(\.isEnabled) private var isEnabled
    @Environment(\.isFocused) private var isFocused

    func makeBody(configuration: Configuration) -> some View {
        configuration.label
            .font(.headline)
            .frame(maxWidth: .infinity)
            .padding(.vertical, Space.inset)
            .padding(.horizontal, Space.inset * 1.5)
            .foregroundStyle(isFocused ? .ink : .onLeaf)
            .background(isFocused ? .lamp : .leaf, in: .rect(cornerRadius: Space.round))
            .opacity(configuration.isPressed ? 0.75 : isEnabled ? 1 : 0.45)
            .scaleEffect(isFocused ? 1.04 : 1)
            .animation(.easeOut(duration: 0.15), value: isFocused)
    }
}

extension ButtonStyle where Self == MainButton {
    static var main: MainButton { MainButton() }
}

/// Looks like what is in it, and works everywhere between its edges. The
/// system's plain style only does where a word or a picture is.
struct WholeButton: ButtonStyle {
    @Environment(\.isEnabled) private var isEnabled

    func makeBody(configuration: Configuration) -> some View {
        configuration.label
            .contentShape(.rect)
            .opacity(configuration.isPressed ? 0.6 : isEnabled ? 1 : 0.45)
    }
}

extension ButtonStyle where Self == WholeButton {
    static var whole: WholeButton { WholeButton() }
}

/// What went wrong, in words.
struct ProblemText: View {
    let text: String

    var body: some View {
        if !text.isEmpty {
            Label(text, systemImage: "exclamationmark.triangle")
                .font(.callout)
                .foregroundStyle(.danger)
                .padding(Space.inset)
                .frame(maxWidth: .infinity, alignment: .leading)
                .background(.softDanger, in: .rect(cornerRadius: Space.round * 0.7))
                .accessibilityIdentifier("problem")
        }
    }
}

/// For pages where nothing is yet.
struct Nothing<Action: View>: View {
    let title: String
    let text: String
    var shape = "server"
    @ViewBuilder var action: Action

    var body: some View {
        VStack(spacing: Space.gap) {
            DeviceArt(shape: shape, isOn: false)
                .frame(maxWidth: Space.gap * 14)
            Text(title).font(.sectionTitle)
            Text(text).foregroundStyle(.muted).multilineTextAlignment(.center)
            action.frame(maxWidth: Space.gap * 20)
        }
        .padding(Space.gap * 2)
        .frame(maxWidth: .infinity)
    }
}

extension Nothing where Action == EmptyView {
    init(title: String, text: String, shape: String = "server") {
        self.init(title: title, text: text, shape: shape) {}
    }
}

import PorchsideCore
import SwiftUI

/// The picture of a film. Those without one get their own, always the same.
struct Poster: View {
    let item: Media
    let title: String
    var note = ""
    @Environment(Home.self) private var home

    var body: some View {
        Color.clear
            .aspectRatio(2 / 3, contentMode: .fit)
            .overlay {
                if item.poster {
                    Photo(address: home.server.posterAddress(media: item.id), size: 330) { _ in made }
                } else {
                    made
                }
            }
            .clipShape(.rect(cornerRadius: Space.round * 0.7))
            .accessibilityHidden(true)
    }

    private var made: some View {
        GeometryReader { area in
            let width = area.size.width
            let colours = posterColours(title: title)
            ZStack(alignment: .bottomLeading) {
                LinearGradient(colors: [Color(number: colours.top), Color(number: colours.bottom)], startPoint: .top, endPoint: .bottom)
                Circle()
                    .fill(Color(number: colours.top).mix(with: .lamp, by: 0.5).opacity(0.6))
                    .frame(width: width * 0.72)
                    .position(x: width * 0.82, y: width * 0.5)
                VStack(alignment: .leading, spacing: width * 0.03) {
                    Text(title)
                        .font(.custom("BricolageGrotesque-Bold", fixedSize: width * 0.13))
                        .lineLimit(5)
                    if !note.isEmpty { Text(note).font(.system(size: width * 0.075, weight: .medium)).opacity(0.85) }
                }
                .foregroundStyle(.white)
                .padding(width * 0.09)
            }
        }
    }
}

extension Color {
    /// Red, green and blue in one number.
    init(number: UInt32) {
        self.init(
            red: Double(number >> 16 & 255) / 255, green: Double(number >> 8 & 255) / 255, blue: Double(number & 255) / 255
        )
    }
}

/// One film or episode, with how far someone has come.
struct FilmCard: View {
    let title: Title
    let name: String
    /// On the page of its show, an episode is already named by its number.
    var isOnShow = false
    @Environment(Home.self) private var home

    var body: some View {
        if let item = title.copies.first {
            Button { home.showing = .film(item.id) } label: {
                CoverCard(name: name, about: about(item)) {
                    Poster(item: item, title: title.title, note: note(item))
                        .overlay(alignment: .bottom) { progress(item) }
                }
            }
            .coverStyle()
            .disabled(!item.online)
            .opacity(item.online ? 1 : 0.5)
            .contextMenu {
                ForEach(title.copies.filter(\.online), id: \.id) { copy in
                    Button("Play from \(copy.device)", systemImage: "play") { home.showing = .film(copy.id) }
                }
            }
            .accessibilityIdentifier("film \(name)")
        }
    }

    private func about(_ item: Media) -> String {
        if !item.online { return "\(item.device) is off" }
        if item.episode != nil { return isOnShow ? "" : mediaLabel(item: item) }
        return item.year.map(String.init) ?? ""
    }

    private func note(_ item: Media) -> String {
        // The line stays free for how far someone has come.
        if finished(item: item) || watched(item: item) > 0.01 { return "\u{a0}" }
        return item.episode.map { "S\(item.season ?? 1) E\($0)" } ?? item.year.map(String.init) ?? ""
    }

    @ViewBuilder
    private func progress(_ item: Media) -> some View {
        if finished(item: item) {
            Text("Watched")
                .font(.caption.weight(.semibold))
                .padding(.horizontal, 9)
                .padding(.vertical, 4)
                .background(.raised, in: .capsule)
                .padding(8)
                .frame(maxWidth: .infinity, alignment: .trailing)
        } else if watched(item: item) > 0.01 {
            GeometryReader { area in
                ZStack(alignment: .leading) {
                    Capsule().fill(.black.opacity(0.45))
                    Capsule().fill(.lamp).frame(width: area.size.width * watched(item: item))
                }
            }
            .frame(height: Space.gap * 0.36)
            .padding(Space.gap * 0.7)
        }
    }
}

/// A picture with words below it.
struct CoverCard<Cover: View>: View {
    let name: String
    let about: String
    @ViewBuilder let cover: Cover

    var body: some View {
        VStack(alignment: .leading, spacing: 3) {
            cover.padding(.bottom, 5)
            Text(name).font(.cardTitle).lineLimit(2).multilineTextAlignment(.leading)
            Text(about.isEmpty ? " " : about).font(.footnote).foregroundStyle(.muted).lineLimit(1).minimumScaleFactor(0.75)
        }
        #if os(tvOS)
        .frame(maxHeight: .infinity, alignment: .top)
        .padding(18)
        .background(.surface)
        #endif
        .accessibilityElement(children: .combine)
    }
}

extension View {
    @ViewBuilder
    func coverStyle() -> some View {
        #if os(tvOS)
        buttonStyle(.card)
        #else
        buttonStyle(.whole)
        #endif
    }
}

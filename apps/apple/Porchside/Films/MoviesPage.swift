import PorchsideCore
import SwiftUI

#if os(tvOS)
private let columns = [GridItem(.adaptive(minimum: 260), spacing: Space.gap, alignment: .top)]
private let shelfWidth: CGFloat = 260
#else
private let shelfWidth: CGFloat = 126
private let columns = [GridItem(.adaptive(minimum: 104, maximum: 190), spacing: Space.gap, alignment: .top)]
#endif

struct MoviesPage: View {
    @Environment(Home.self) private var home
    @State private var words = ""
    @State private var kind = Kind.all

    private enum Kind: String, CaseIterable {
        case all, films, shows
    }

    private enum Item: Identifiable {
        case film(Title), show(Show)

        var id: String {
            switch self {
            case let .film(film): film.key
            case let .show(show): "show \(show.title)"
            }
        }

        var title: String {
            switch self {
            case let .film(film): film.title
            case let .show(show): show.title
            }
        }
    }

    private var shown: [Item] {
        guard let shelf = home.shelf else { return [] }
        let films = kind == .shows ? [] : shelf.films.map(Item.film)
        let shows = kind == .films ? [] : shelf.shows.map(Item.show)
        return (films + shows)
            .filter { words.isEmpty || titleMatches(title: $0.title, words: words) }
            .sorted { $0.title.localizedStandardCompare($1.title) == .orderedAscending }
    }

    private var isEmpty: Bool { home.shelf.map { $0.films.isEmpty && $0.shows.isEmpty } ?? false }

    var body: some View {
        ScrollView {
            VStack(alignment: .leading, spacing: Space.gap * 1.6) {
                ProblemText(text: home.problem)
                if isEmpty {
                    Nothing(
                        title: "No movies yet",
                        text: home.user.isAdmin
                            ? "Choose a folder with movies or shows on any of your devices. Subtitles next to them are found as well."
                            : "When someone shares movies with you, they appear here."
                    ) {
                        if home.user.isAdmin { Button("Open Settings") { home.room = .settings }.buttonStyle(.main) }
                    }
                } else if let shelf = home.shelf {
                    let isWhole = words.isEmpty && kind == .all
                    if isWhole, !shelf.carryOn.isEmpty {
                        Text("Carry on watching").font(.sectionTitle).accessibilityAddTraits(.isHeader)
                        ScrollView(.horizontal) {
                            LazyHStack(alignment: .top, spacing: Space.gap) {
                                ForEach(shelf.carryOn.prefix(12), id: \.key) { title in
                                    FilmCard(title: title, name: title.title).frame(width: shelfWidth)
                                }
                            }
                            .padding(.vertical, Space.gap * 0.5)
                        }
                        .scrollClipDisabled()
                        .scrollIndicators(.hidden)
                        Text("Everything").font(.sectionTitle).accessibilityAddTraits(.isHeader)
                    }
                    if !shelf.films.isEmpty, !shelf.shows.isEmpty {
                        Picker("Show only", selection: $kind) {
                            ForEach(Kind.allCases, id: \.self) { Text($0.rawValue.capitalized) }
                        }
                        .pickerStyle(.segmented)
                    }
                    LazyVGrid(columns: columns, spacing: Space.gap * 1.3) {
                        ForEach(shown) { item in
                            switch item {
                            case let .film(film): FilmCard(title: film, name: film.title)
                            case let .show(show): ShowCard(show: show)
                            }
                        }
                    }
                    if shown.isEmpty { Text("Nothing matches “\(words)”.").foregroundStyle(.muted) }
                } else if home.problem.isEmpty {
                    ProgressView().frame(maxWidth: .infinity, minHeight: 200)
                }
            }
            .padding(.horizontal, Space.gap)
            .padding(.bottom, Space.gap * 4)
        }
        .background(.ground)
        #if os(iOS)
        .navigationTitle("Movies")
        .refreshable { await home.loadFilms() }
        .searchable(if: !isEmpty, text: $words, prompt: "Find a title")
        #endif
        .task { await home.loadFilms() }
    }
}

private struct ShowCard: View {
    let show: Show

    private var episodes: [Title] { show.seasons.flatMap(\.episodes) }

    var body: some View {
        if let item = episodes.first(where: { $0.copies[0].poster })?.copies.first ?? episodes.first?.copies.first {
            NavigationLink(value: Route.show(show.title)) {
                CoverCard(name: show.title, about: "\(episodes.count) \(episodes.count == 1 ? "episode" : "episodes")") {
                    Poster(item: item, title: show.title, note: "Show")
                }
            }
            .coverStyle()
            .accessibilityIdentifier("show \(show.title)")
        }
    }
}

struct ShowPage: View {
    let title: String
    @Environment(Home.self) private var home

    var body: some View {
        ScrollView {
            VStack(alignment: .leading, spacing: Space.gap * 1.4) {
                #if os(tvOS)
                Text(title).font(.pageTitle)
                #endif
                if let show = home.shelf?.shows.first(where: { $0.title == title }) {
                    ForEach(show.seasons, id: \.number) { season in
                        Text("Season \(season.number)").font(.sectionTitle).accessibilityAddTraits(.isHeader)
                        LazyVGrid(columns: columns, spacing: Space.gap * 1.3) {
                            ForEach(season.episodes, id: \.key) { episode in
                                FilmCard(title: episode, name: "Episode \(episode.copies[0].episode ?? 0)", isOnShow: true)
                            }
                        }
                    }
                } else {
                    Text("This show isn't in your library.").foregroundStyle(.muted)
                }
            }
            .padding(.horizontal, Space.gap)
            .padding(.bottom, Space.gap * 4)
        }
        .background(.ground)
        #if os(iOS)
        .navigationTitle(title)
        #endif
    }
}

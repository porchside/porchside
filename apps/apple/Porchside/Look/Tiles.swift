import SwiftUI

/// A grid of things to choose from. A remote can only get to what is already
/// there, and lazy grids leave out what is below the edge of the screen. So on
/// a TV, the first row is always there.
struct Tiles<Item, ID: Hashable, Tile: View>: View {
    let items: [Item]
    let id: KeyPath<Item, ID>
    let columns: [GridItem]
    /// How many are next to each other on a TV, which are all equally wide.
    let onTV: Int
    var spacing = Space.gap
    @ViewBuilder let tile: (Item) -> Tile

    var body: some View {
        #if os(tvOS)
        VStack(spacing: spacing) {
            HStack(alignment: .top, spacing: Space.gap) {
                ForEach(items.prefix(onTV), id: id) { tile($0).frame(maxWidth: .infinity) }
                ForEach(min(items.count, onTV) ..< onTV, id: \.self) { _ in Color.clear.frame(maxWidth: .infinity, maxHeight: 1) }
            }
            if items.count > onTV {
                LazyVGrid(columns: Array(repeating: GridItem(.flexible(), spacing: Space.gap, alignment: .top), count: onTV), spacing: spacing) {
                    ForEach(items.dropFirst(onTV), id: id, content: tile)
                }
            }
        }
        #else
        LazyVGrid(columns: columns, spacing: spacing) { ForEach(items, id: id, content: tile) }
        #endif
    }
}

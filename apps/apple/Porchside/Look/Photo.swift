import ImageIO
import PorchsideCore
import SwiftUI

/// A picture from the server, or something else until it is there. That gets to
/// know if it never will be.
struct Photo<Other: View>: View {
    let address: String
    /// How large it is shown at most.
    let size: CGFloat
    var mode = ContentMode.fill
    @ViewBuilder let other: (_ isMissing: Bool) -> Other
    @Environment(Home.self) private var home
    @Environment(\.displayScale) private var scale
    @State private var picture: UIImage?
    @State private var isMissing = false

    var body: some View {
        ZStack {
            if let picture {
                Image(uiImage: picture).resizable().aspectRatio(contentMode: mode)
            } else {
                other(isMissing)
            }
        }
        .task(id: address) {
            isMissing = false
            picture = await Pictures.load(address, headers: home.server.headers(), pixels: Int(size * scale))
            isMissing = picture == nil && !Task.isCancelled
        }
    }
}

enum Pictures {
    private static let cache = NSCache<NSString, UIImage>()

    static func load(_ address: String, headers: [Header], pixels: Int) async -> UIImage? {
        let key = "\(pixels) \(address)" as NSString
        if let known = cache.object(forKey: key) { return known }
        guard let request = URLRequest(address, headers: headers),
              let (data, answer) = try? await Connection.shared.session.data(for: request),
              (answer as? HTTPURLResponse)?.statusCode == 200,
              let picture = await shrink(data, to: pixels)
        else { return nil }
        cache.setObject(picture, forKey: key)
        return picture
    }

    static func forget() {
        cache.removeAllObjects()
    }

    /// Photos have many more pixels than fit on a small tile.
    @concurrent
    private nonisolated static func shrink(_ data: Data, to pixels: Int) async -> UIImage? {
        let options: [CFString: Any] = [
            kCGImageSourceCreateThumbnailFromImageAlways: true,
            kCGImageSourceCreateThumbnailWithTransform: true,
            kCGImageSourceShouldCacheImmediately: true,
            kCGImageSourceThumbnailMaxPixelSize: pixels,
        ]
        guard let source = CGImageSourceCreateWithData(data as CFData, nil),
              let picture = CGImageSourceCreateThumbnailAtIndex(source, 0, options as CFDictionary)
        else { return nil }
        return UIImage(cgImage: picture)
    }
}

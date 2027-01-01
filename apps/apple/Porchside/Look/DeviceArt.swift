import PorchsideCore
import SwiftUI

/// A drawing of a device. Its screen or lamp shines if it is on.
struct DeviceArt: View {
    let shape: String
    var isOn = true

    var body: some View {
        Canvas { context, size in
            let scale = min(size.width / 200, size.height / 130)
            context.translateBy(x: (size.width - 200 * scale) / 2, y: (size.height - 130 * scale) / 2)
            context.scaleBy(x: scale, y: scale)
            if isOn {
                var glow = context
                glow.translateBy(x: 100, y: 66)
                glow.scaleBy(x: 1, y: 0.64)
                let light = Gradient(colors: [.lampGlow, .lampGlow.opacity(0)])
                glow.fill(
                    Path(ellipseIn: CGRect(x: -100, y: -100, width: 200, height: 200)),
                    with: .radialGradient(light, center: .zero, startRadius: 0, endRadius: 100)
                )
            }
            let floor = Path { path in
                path.move(to: CGPoint(x: 14, y: 116))
                path.addLine(to: CGPoint(x: 186, y: 116))
            }
            context.stroke(floor, with: .color(.ink.opacity(0.18)), style: StrokeStyle(lineWidth: 2, lineCap: .round))
            for stroke in drawDevice(shape: shape) {
                draw(stroke, in: context)
            }
        }
        .aspectRatio(200 / 130, contentMode: .fit)
        .opacity(isOn ? 1 : 0.55)
        .animation(.easeOut(duration: 0.6), value: isOn)
        .accessibilityHidden(true)
    }

    private func draw(_ stroke: Stroke, in context: GraphicsContext) {
        let colour: Color = switch stroke.paint {
        case .body: .body
        case .bay: .bay
        case .screen: isOn ? .lamp : .darkScreen
        case .light: isOn ? .lamp : .darkLight
        case .detail: .detail
        }
        switch stroke.outline {
        case let .box(x, y, width, height, round):
            context.fill(Path(roundedRect: CGRect(x: x, y: y, width: width, height: height), cornerRadius: round), with: .color(colour))
        case let .circle(x, y, radius):
            context.fill(Path(ellipseIn: CGRect(x: x - radius, y: y - radius, width: radius * 2, height: radius * 2)), with: .color(colour))
        case let .corners(spots):
            var path = Path()
            path.addLines(spots.map(\.point))
            path.closeSubpath()
            context.fill(path, with: .color(colour))
        case let .line(from, to):
            var path = Path()
            path.addLines([from.point, to.point])
            context.stroke(path, with: .color(colour), style: StrokeStyle(lineWidth: 2.5, lineCap: .round))
        }
    }
}

extension Spot {
    var point: CGPoint { CGPoint(x: x, y: y) }
}

extension Device {
    var shape: String { deviceShape(icon: icon, os: os) }
    var system: String { systemName(os: os) + (online ? "" : ", off") }
    /// Whether someone may send something there.
    var takesFiles: Bool { access.files == .write }
}

/// The house, with its light on.
struct Logo: View {
    var size: CGFloat = 34

    var body: some View {
        HStack(spacing: size * 0.28) {
            Canvas { context, area in
                context.scaleBy(x: area.width / 48, y: area.height / 48)
                var walls = Path()
                walls.addLines([CGPoint(x: 6, y: 21), CGPoint(x: 24, y: 7), CGPoint(x: 42, y: 21)])
                for (from, to) in [((11, 24), (11, 40)), ((37, 24), (37, 40)), ((6, 40), (42, 40))] {
                    walls.addLines([CGPoint(x: from.0, y: from.1), CGPoint(x: to.0, y: to.1)])
                }
                context.stroke(walls, with: .color(.leaf), style: StrokeStyle(lineWidth: 4, lineCap: .round, lineJoin: .round))
                context.fill(Path(ellipseIn: CGRect(x: 19, y: 21, width: 10, height: 10)), with: .color(.lamp))
            }
            .frame(width: size, height: size)
            Text("Porchside").font(.heading(size * 0.76, as: .title)).tracking(-size * 0.015)
        }
        .foregroundStyle(.ink)
        .accessibilityElement(children: .ignore)
        .accessibilityLabel("Porchside")
    }
}

/// A picture for the camera of a phone.
struct Squares: View {
    let rows: [String]

    var body: some View {
        Canvas { context, size in
            guard !rows.isEmpty else { return }
            let side = size.width / CGFloat(rows.count)
            for (y, row) in rows.enumerated() {
                for (x, square) in row.utf8.enumerated() where square == UInt8(ascii: "1") {
                    // A little larger, so that there are no gaps between them.
                    let place = CGRect(x: CGFloat(x) * side, y: CGFloat(y) * side, width: side + 0.4, height: side + 0.4)
                    context.fill(Path(place), with: .color(.black))
                }
            }
        }
        .aspectRatio(1, contentMode: .fit)
        .padding(Space.inset)
        .background(.white, in: .rect(cornerRadius: Space.round))
        .accessibilityLabel("A picture for the camera of a phone")
        .accessibilityIdentifier("squares")
    }
}

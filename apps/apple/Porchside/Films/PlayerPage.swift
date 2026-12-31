import AVFoundation
import PorchsideCore
import SwiftUI

struct PlayerPage: View {
    let id: Int64
    @Environment(Home.self) private var home
    @Environment(\.dismiss) private var dismiss
    @State private var playing: Playing?
    @State private var isShown = true
    @State private var isChoosing = false
    /// Counts what someone does, because the buttons go away some time after it.
    @State private var touched = 0
    @State private var area = Area()

    private nonisolated struct Area: Equatable {
        var width: CGFloat = 0, height: CGFloat = 0, bottom: CGFloat = 0
    }

    var body: some View {
        ZStack {
            Color.black.ignoresSafeArea()
            if let playing {
                Picture(player: playing.player).ignoresSafeArea()
                subtitles(playing)
                #if os(tvOS)
                if !isShown { Sofa(playing: playing) { wake() } }
                #else
                Color.clear
                    .contentShape(.rect)
                    .ignoresSafeArea()
                    .onTapGesture { isShown ? (isShown = false) : wake() }
                    .accessibilityLabel(isShown ? "Hide the buttons" : "Show the buttons")
                    .accessibilityAddTraits(.isButton)
                #endif
                if playing.isWaiting, playing.problem.isEmpty { ProgressView().controlSize(.large).tint(.white).allowsHitTesting(false) }
                if !playing.problem.isEmpty { trouble(playing) }
                if isShown { controls(playing).transition(.opacity) }
            }
        }
        .onGeometryChange(for: Area.self) {
            let edges = $0.safeAreaInsets
            return Area(
                width: $0.size.width + edges.leading + edges.trailing, height: $0.size.height + edges.top + edges.bottom, bottom: edges.bottom
            )
        } action: { area = $0 }
        .animation(.easeOut(duration: 0.2), value: isShown)
        .environment(\.colorScheme, .dark)
        .foregroundStyle(.white)
        .accent(.lamp)
        #if os(iOS)
        .statusBarHidden(!isShown)
        .persistentSystemOverlays(isShown ? .automatic : .hidden)
        #else
        .onPlayPauseCommand {
            playing?.toggle()
            wake()
        }
        .onExitCommand { isShown && playing?.isPaused == false && playing?.isWaiting == false ? (isShown = false) : dismiss() }
        #endif
        .task {
            let playing = Playing(server: home.server)
            self.playing = playing
            await playing.open(id)
        }
        .task(id: touched) {
            try? await Task.sleep(for: .seconds(4))
            // VoiceOver can only read what is there.
            guard !Task.isCancelled, !UIAccessibility.isVoiceOverRunning, !isChoosing else { return }
            if let playing, !playing.isPaused, !playing.isWaiting { isShown = false }
        }
        .onChange(of: playing?.isWaiting) { touched += 1 }
        .onChange(of: playing?.isPaused) { wake() }
        .onChange(of: playing?.isOver) { if playing?.isOver == true { dismiss() } }
        .onDisappear {
            playing?.close()
            Task {
                // So that the page behind shows how far this was watched.
                try? await Task.sleep(for: .milliseconds(400))
                await home.loadFilms()
            }
        }
        .paper(isPresented: $isChoosing, onDismiss: wake) { if let playing { Choices(playing: playing) } }
    }

    private func wake() {
        isShown = true
        touched += 1
    }

    /// They are on the film, even if a phone is held upright.
    private func subtitles(_ playing: Playing) -> some View {
        let below = (area.height - area.width / playing.shape) / 2 - area.bottom
        #if os(tvOS)
        let buttons = Space.gap * 9
        #else
        let buttons = Space.gap * 7.5
        #endif
        return VStack(spacing: 4) {
            Spacer()
            ForEach(Array(playing.said.enumerated()), id: \.offset) { _, said in
                Text(said.text)
                    .italic(said.italic)
                    .multilineTextAlignment(.center)
                    .padding(.horizontal, Space.inset * 0.7)
                    .padding(.vertical, Space.inset * 0.2)
                    .background(.black.opacity(0.6), in: .rect(cornerRadius: 8))
            }
            if playing.isTextMissing, playing.text != 0 {
                Text("The subtitles can't be loaded right now.").font(.footnote).opacity(0.8)
            }
        }
        .font(.system(size: Space.gap * 1.45, weight: .medium))
        .padding(.horizontal, Space.gap * 2)
        .padding(.bottom, max(below + Space.gap * 0.8, isShown ? buttons : Space.gap * 1.6))
        .allowsHitTesting(false)
        .accessibilityElement(children: .combine)
        .accessibilityIdentifier("subtitles")
    }

    private func trouble(_ playing: Playing) -> some View {
        VStack(spacing: Space.gap) {
            Text(playing.problem).multilineTextAlignment(.center)
            Button("Try again") { playing.retry() }.buttonStyle(.main)
        }
        .padding(Space.gap * 1.6)
        .frame(maxWidth: Space.gap * 28)
        .background(.surface, in: .rect(cornerRadius: Space.round))
        .accessibilityIdentifier("trouble")
    }

    private func controls(_ playing: Playing) -> some View {
        VStack(spacing: Space.gap) {
            HStack(alignment: .top, spacing: Space.gap) {
                #if os(iOS)
                RoundButton(name: "Close", icon: "xmark") { dismiss() }
                #endif
                VStack(alignment: .leading, spacing: 2) {
                    Text(playing.film?.item.title ?? "").font(.sectionTitle).lineLimit(2)
                    if let item = playing.film?.item { Text(mediaLabel(item: item)).font(.callout).opacity(0.75) }
                }
                Spacer()
            }
            Spacer()
            #if os(iOS)
            if playing.problem.isEmpty { buttons(playing) }
            Spacer()
            #endif
            Timeline(playing: playing) { touched += 1 }
            #if os(tvOS)
            buttons(playing)
            #endif
        }
        .padding(Space.gap * 1.3)
        #if os(tvOS)
        .environment(\.onFocus) { touched += 1 }
        #endif
        .background {
            LinearGradient(
                stops: [.init(color: .black.opacity(0.7), location: 0), .init(color: .clear, location: 0.3),
                        .init(color: .clear, location: 0.6), .init(color: .black.opacity(0.8), location: 1)],
                startPoint: .top, endPoint: .bottom
            )
            .ignoresSafeArea()
            .allowsHitTesting(false)
        }
    }

    private func buttons(_ playing: Playing) -> some View {
        HStack(spacing: Space.gap * 1.6) {
            if !(playing.subtitles.isEmpty && playing.sounds.count < 2) {
                RoundButton(name: "Subtitles and sound", icon: "captions.bubble") { isChoosing = true }
            }
            RoundButton(name: "Back 10 seconds", icon: "gobackward.10") { act { playing.skip(-10) } }
            RoundButton(name: playing.isPaused ? "Play" : "Pause", icon: playing.isPaused ? "play.fill" : "pause.fill", isLarge: true) { act { playing.toggle() } }
            RoundButton(name: "Forward 30 seconds", icon: "goforward.30") { act { playing.skip(30) } }
            if playing.film?.next != nil {
                RoundButton(name: "Next episode", icon: "forward.end.fill") { act { playing.playNext() } }
            }
        }
        #if os(tvOS)
        .focusSection()
        #endif
    }

    private func act(_ work: () -> Void) {
        work()
        touched += 1
    }
}

#if os(tvOS)
private extension EnvironmentValues {
    /// Going from one button to the next keeps them there.
    @Entry var onFocus: () -> Void = {}
}
#endif

private struct RoundButton: View {
    let name: String
    let icon: String
    var isLarge = false
    let action: () -> Void
    #if os(tvOS)
    @Environment(\.onFocus) private var onFocus
    @FocusState private var isFocused: Bool
    #endif

    var body: some View {
        let size = Space.gap * (isLarge ? 4.6 : 3.4)
        Button(action: action) {
            Image(systemName: icon)
                .font(.system(size: size * 0.42, weight: .medium))
                .frame(width: size, height: size)
                #if os(iOS)
                .background(.black.opacity(0.4), in: .circle)
                #endif
                .contentShape(.circle)
        }
        #if os(tvOS)
        .buttonBorderShape(.circle)
        .focused($isFocused)
        .onChange(of: isFocused) { if isFocused { onFocus() } }
        #else
        .buttonStyle(.plain)
        #endif
        .accessibilityLabel(name)
        .accessibilityIdentifier(name)
    }
}

/// Where the film is, and a way to another moment.
private struct Timeline: View {
    let playing: Playing
    let onTouch: () -> Void
    @State private var chosen: Double?
    #if os(tvOS)
    @FocusState private var isFocused: Bool
    @State private var steps = 0
    @State private var lastStep = Date.distantPast
    #endif

    private var shown: Double { chosen ?? playing.time }

    var body: some View {
        HStack(spacing: Space.gap) {
            Text(formatClock(seconds: shown)).accessibilityIdentifier("time")
            #if os(iOS)
            Slider(value: Binding { shown } set: { chosen = $0 }, in: 0 ... max(1, playing.length)) { isMoving in
                onTouch()
                guard !isMoving, let to = chosen else { return }
                playing.seek(to: to)
                chosen = nil
            }
            .accessibilityLabel("Moment")
            .accessibilityValue(formatClock(seconds: shown))
            #else
            GeometryReader { area in
                ZStack(alignment: .leading) {
                    Capsule().fill(.white.opacity(0.28))
                    Capsule().fill(.lamp).frame(width: area.size.width * min(1, shown / max(1, playing.length)))
                }
            }
            .frame(height: isFocused ? 16 : 9)
            .frame(height: 40)
            .animation(.easeOut(duration: 0.15), value: isFocused)
            .focusable()
            .focused($isFocused)
            .onChange(of: isFocused) { if isFocused { onTouch() } }
            .onMoveCommand { direction in
                if direction == .left { step(-1) }
                if direction == .right { step(1) }
            }
            .task(id: chosen) {
                // Goes there once the presses have stopped.
                guard let to = chosen else { return }
                try? await Task.sleep(for: .milliseconds(600))
                guard !Task.isCancelled else { return }
                playing.seek(to: to)
                chosen = nil
            }
            .accessibilityLabel("Moment")
            #endif
            Text(formatClock(seconds: playing.length))
        }
        .font(.callout.monospacedDigit())
    }

    #if os(tvOS)
    /// The more presses, the larger the steps.
    private func step(_ direction: Double) {
        onTouch()
        steps = Date.now.timeIntervalSince(lastStep) < 0.7 ? steps + 1 : 0
        lastStep = .now
        let size: Double = steps < 4 ? 10 : steps < 10 ? 30 : 120
        chosen = min(max(0, shown + direction * size), max(0, playing.length - 1))
    }
    #endif
}

#if os(tvOS)
/// What the remote does while nothing but the film is seen.
private struct Sofa: View {
    let playing: Playing
    let onWake: () -> Void

    var body: some View {
        Button(action: onWake) { Color.clear.frame(maxWidth: .infinity, maxHeight: .infinity) }
            .buttonStyle(Unseen())
            .ignoresSafeArea()
            .onMoveCommand { direction in
                if direction == .left { playing.skip(-10) }
                if direction == .right { playing.skip(10) }
                onWake()
            }
            .accessibilityLabel("Show the buttons")
    }

    private struct Unseen: ButtonStyle {
        func makeBody(configuration: Configuration) -> some View { configuration.label.contentShape(.rect) }
    }
}
#endif

/// Subtitles and sound.
private struct Choices: View {
    let playing: Playing

    var body: some View {
        Paper(title: "Subtitles and sound") {
            if !playing.subtitles.isEmpty {
                Text("Subtitles").font(.sectionTitle)
                row("Off", isOn: playing.text == 0) { playing.choose(text: 0) }
                ForEach(playing.subtitles, id: \.id) { choice in
                    row(choice.label, isOn: playing.text == choice.id) { playing.choose(text: choice.id) }
                }
                if playing.text != 0 {
                    HStack {
                        Text(moved).frame(maxWidth: .infinity, alignment: .leading)
                        Button("Earlier") { playing.move(by: -0.25) }
                        Button("Later") { playing.move(by: 0.25) }
                    }
                    #if os(iOS)
                    .buttonStyle(.bordered)
                    #endif
                }
            }
            if playing.sounds.count > 1 {
                Text("Sound").font(.sectionTitle).padding(.top, Space.gap)
                ForEach(playing.sounds, id: \.id) { choice in
                    row(choice.label, isOn: playing.track == choice.id) { playing.choose(track: choice.id) }
                }
            }
        }
        #if os(iOS)
        .presentationDetents([.medium, .large])
        #endif
    }

    private var moved: String {
        playing.shift == 0 ? "On time" : "\(abs(playing.shift).formatted()) s \(playing.shift < 0 ? "earlier" : "later")"
    }

    private func row(_ name: String, isOn: Bool, action: @escaping () -> Void) -> some View {
        Button(action: action) {
            HStack {
                Text(name).frame(maxWidth: .infinity, alignment: .leading)
                if isOn { Image(systemName: "checkmark").fontWeight(.semibold).foregroundStyle(.leaf) }
            }
            .padding(.vertical, Space.inset * 0.7)
            .padding(.horizontal, Space.inset)
        }
        .tileStyle()
        .accessibilityAddTraits(isOn ? .isSelected : [])
    }
}

/// The picture itself.
private struct Picture: UIViewRepresentable {
    let player: AVPlayer

    func makeUIView(context: Context) -> LayerView {
        let view = LayerView()
        view.isUserInteractionEnabled = false
        (view.layer as? AVPlayerLayer)?.player = player
        return view
    }

    func updateUIView(_ view: LayerView, context: Context) {}

    final class LayerView: UIView {
        override static var layerClass: AnyClass { AVPlayerLayer.self }
    }
}

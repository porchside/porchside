import AVFoundation
import MediaPlayer
import PorchsideCore
import SwiftUI

/// A film while someone watches it.
@Observable
final class Playing {
    private(set) var film: Film?
    private(set) var time = 0.0
    private(set) var length = 0.0
    /// How wide the picture is for its height.
    private(set) var shape: CGFloat = 16 / 9
    private(set) var isPaused = false
    private(set) var isWaiting = true
    private(set) var problem = ""
    private(set) var said: [Said] = []
    /// Which sound, and which subtitles. Zero is none.
    private(set) var track: Int64 = 0
    private(set) var text: Int64 = 0
    private(set) var isTextMissing = false
    private(set) var shift = 0.0
    private(set) var isOver = false

    let player = AVPlayer()
    @ObservationIgnored private let server: Server
    @ObservationIgnored private var way = Way.direct
    /// Where the video that is played now begins in the film.
    @ObservationIgnored private var begin = 0.0
    @ObservationIgnored private var pieces: Pieces?
    @ObservationIgnored private var texts: Texts?
    @ObservationIgnored private var round = 0
    @ObservationIgnored private var isSeeking = false
    /// Whether it plays unless someone or the system pauses it.
    @ObservationIgnored private var isGoing = false
    @ObservationIgnored private var pausedAt = Date.now
    @ObservationIgnored private var asked: Int64 = 0
    @ObservationIgnored private var hasPlayed = false
    @ObservationIgnored private var failedAt = -1.0
    @ObservationIgnored private var clock: Any?
    @ObservationIgnored private var watching: [NSKeyValueObservation] = []
    @ObservationIgnored private var saving: Task<Void, Never>?
    @ObservationIgnored private var following: Task<Void, Never>?

    init(server: Server) {
        self.server = server
        // Another screen in the house couldn't sign in to get the film.
        player.allowsExternalPlayback = false
    }

    // Opening

    func open(_ id: Int64) async {
        round += 1
        let mine = round
        asked = id
        (film, problem, isWaiting, isOver, said) = (nil, "", true, false, [])
        Sound.turnOn()
        do {
            let film = try await server.film(id: id)
            // Someone may have closed it, or opened another one.
            guard mine == round else { return }
            self.film = film
            length = film.length
            (track, shift) = (0, 0)
            let isOff = UserDefaults.standard.string(forKey: "subtitles") == "off"
            show(text: isOff ? 0 : usualText(files: film.files, info: film.info, languages: Locale.preferredLanguages))
            way = film.info.map { appleWay(info: $0, track: 0) } ?? .direct
            listen()
            await start(at: film.start)
        } catch {
            if mine == round { stop(because: error.words) }
        }
    }

    private func start(at moment: Double) async {
        guard let film else { return }
        round += 1
        let mine = round
        (isWaiting, isPaused, isGoing, problem) = (true, false, false, "")
        time = moment > 0.5 ? moment : 0
        hasPlayed = false
        watching = []
        player.replaceCurrentItem(with: nil)
        await leavePieces()
        guard mine == round else { return }
        do {
            let asset: AVURLAsset?
            if way == .direct {
                begin = 0
                asset = AVURLAsset(server.filmAddress(media: film.item.id), server: server)
            } else {
                let begun = try await server.beginPieces(
                    media: film.item.id, at: time, pictureToo: way == .convert, track: UInt32(track),
                    codec: film.info?.video?.codec ?? "h264"
                )
                guard mine == round else { return try await server.endPieces(key: begun.key) }
                (pieces, begin) = (begun, begun.start)
                do { try await server.waitForPieces(key: begun.key) } catch {
                    if mine == round { await fail() }
                    return
                }
                asset = URL(string: begun.list).map { AVURLAsset(url: $0) }
            }
            guard mine == round, let asset else { return }
            let item = AVPlayerItem(asset: asset)
            follow(item, round: mine)
            player.replaceCurrentItem(with: item)
        } catch {
            if mine == round { stop(because: error.words) }
        }
    }

    private func follow(_ item: AVPlayerItem, round mine: Int) {
        watching = [
            item.observe(\.status) { [weak self] item, _ in
                let status = item.status
                Task { @MainActor in
                    guard let self, mine == self.round else { return }
                    if status == .readyToPlay { await self.begin(item, round: mine) }
                    if status == .failed { await self.fail() }
                }
            },
            player.observe(\.timeControlStatus) { [weak self] player, _ in
                let status = player.timeControlStatus
                Task { @MainActor in
                    guard let self, mine == self.round else { return }
                    if status == .playing { self.isWaiting = false }
                    if status == .waitingToPlayAtSpecifiedRate { self.isWaiting = true }
                    // The system pauses it as well, for a call or when headphones are gone.
                    if status == .paused, self.isGoing, !self.isSeeking, self.player.timeControlStatus == .paused { self.pause() }
                }
            },
        ]
    }

    /// Goes to the right moment once the film is there.
    private func begin(_ item: AVPlayerItem, round mine: Int) async {
        if way == .direct {
            // Some files play without a picture and without a word about it.
            let pictures = try? await item.asset.loadTracks(withMediaType: .video)
            var canShow = pictures == nil || film?.info?.video == nil
            for picture in pictures ?? [] where (try? await picture.load(.isPlayable)) == true { canShow = true }
            guard mine == round else { return }
            guard canShow else { return await fail() }
            if item.duration.isNumeric { length = item.duration.seconds }
        }
        if time - begin > 0.3 {
            isSeeking = true
            _ = await item.seek(to: CMTime(seconds: time - begin, preferredTimescale: 600), toleranceBefore: .zero, toleranceAfter: .zero)
            isSeeking = false
        }
        guard mine == round, !isPaused else { return }
        isGoing = true
        player.play()
        tell()
    }

    /// Some files claim to be playable and then aren't.
    private func fail() async {
        if way != .direct, hasPlayed, abs(time - failedAt) > 1 {
            // It worked until now, so the connection was lost for a while.
            failedAt = time
            return await start(at: time)
        }
        if film?.info?.video != nil, let next = nextWay(way: way) {
            way = next
            return await start(at: time)
        }
        stop(because: "This video can't be played here. The device may have gone to sleep, or the file may be damaged.")
    }

    private func stop(because reason: String) {
        (problem, isWaiting, isPaused, isGoing) = (reason, false, true, false)
        player.pause()
    }

    // While it plays

    private func listen() {
        guard clock == nil else { return }
        clock = player.addPeriodicTimeObserver(forInterval: CMTime(value: 1, timescale: 8), queue: .main) { [weak self] now in
            MainActor.assumeIsolated { self?.tick(now.seconds) }
        }
        saving = Task { [weak self] in
            while !Task.isCancelled {
                try? await Task.sleep(for: .seconds(10))
                guard let self else { return }
                if !isPaused { await save() }
            }
        }
        following = Task { [weak self] in
            for await _ in NotificationCenter.default.notifications(named: AVPlayerItem.didPlayToEndTimeNotification).map({ _ in }) {
                await self?.end()
            }
        }
        useRemote()
    }

    private func tick(_ now: Double) {
        guard now.isFinite, !isSeeking, player.currentItem?.status == .readyToPlay else { return }
        time = begin + now
        if player.timeControlStatus == .playing { hasPlayed = true }
        if let size = player.currentItem?.presentationSize, size.width > 0, size.height > 0, shape != size.width / size.height {
            shape = size.width / size.height
        }
        guard let texts else {
            if !said.isEmpty { said = [] }
            return
        }
        let current = texts.at(time: time)
        if current != said { said = current }
        let at = time
        Task {
            let isThere = await texts.follow(time: at)
            if texts === self.texts { isTextMissing = !isThere }
        }
    }

    private func end() async {
        guard film != nil, !isOver else { return }
        // A converted video also ends when converting stops early.
        if way != .direct, length - time > 15 { return await fail() }
        time = length
        (isPaused, isGoing) = (true, false)
        await save()
        if let next = film?.next, next.online { await open(next.id) } else { isOver = true }
    }

    private func save() async {
        guard let film, length > 0, time >= 5 else { return }
        try? await server.saveProgress(media: film.item.id, position: time, duration: length)
    }

    // What someone does

    func toggle() {
        guard problem.isEmpty else { return }
        guard isPaused else { return pause() }
        // The server throws away what it converted when nobody asks for it.
        if way != .direct, Date.now.timeIntervalSince(pausedAt) > 120 {
            Task { await start(at: time) }
            return
        }
        (isPaused, isGoing) = (false, true)
        player.play()
        tell()
    }

    private func pause() {
        guard !isPaused else { return }
        (isPaused, isGoing, pausedAt) = (true, false, .now)
        player.pause()
        Task { await save() }
        tell()
    }

    func skip(_ seconds: Double) { seek(to: time + seconds) }

    func seek(to moment: Double) {
        time = min(max(0, moment), max(0, length - 1))
        guard let item = player.currentItem, item.status == .readyToPlay else {
            Task { await start(at: time) }
            return
        }
        let inside = time - begin
        // Far ahead, nothing has been converted yet. Far behind, the server has thrown it away.
        let there = inside < item.currentTime().seconds ? item.loadedTimeRanges : item.seekableTimeRanges
        let ready = there.map(\.timeRangeValue).contains { $0.start.seconds <= inside && inside <= $0.end.seconds }
        guard way == .direct || ready else {
            Task { await start(at: time) }
            return
        }
        isSeeking = true
        let mine = round
        Task {
            let isDone = await item.seek(to: CMTime(seconds: inside, preferredTimescale: 600), toleranceBefore: .zero, toleranceAfter: .zero)
            // A newer jump ends this one, and is still on its way.
            if isDone || mine != round { isSeeking = false }
            tell()
        }
    }

    func playNext() {
        guard let next = film?.next else { return }
        Task {
            await save()
            await open(next.id)
        }
    }

    func retry() {
        Task {
            if let film { await start(at: time > 0 ? time : film.start) } else { await open(asked) }
        }
    }

    private var names: [String: String] {
        guard let info = film?.info else { return [:] }
        let codes = languagesIn(info: info)
        return Dictionary(uniqueKeysWithValues: codes.compactMap { code in
            Locale.current.localizedString(forLanguageCode: code).map { (code, $0) }
        })
    }

    var sounds: [Choice] { film?.info.map { soundChoices(info: $0, names: names) } ?? [] }
    var subtitles: [Choice] { film.map { textChoices(files: $0.files, info: $0.info, names: names) } ?? [] }

    func choose(track: Int64) {
        guard let info = film?.info, track != self.track else { return }
        self.track = track
        way = appleWay(info: info, track: UInt32(track))
        Task { await start(at: time) }
    }

    func choose(text: Int64) {
        UserDefaults.standard.set(text == 0 ? "off" : "on", forKey: "subtitles")
        show(text: text)
    }

    private func show(text: Int64) {
        (self.text, isTextMissing, said) = (text, false, [])
        guard let film, text != 0 else { return texts = nil }
        texts = Texts(server: server, media: film.item.id, choice: text, length: length)
        texts?.setShift(seconds: shift)
    }

    func move(by seconds: Double) {
        shift = ((shift + seconds) * 4).rounded() / 4
        texts?.setShift(seconds: shift)
        said = texts?.at(time: time) ?? []
    }

    // Leaving

    func close() {
        round += 1
        player.pause()
        saving?.cancel()
        following?.cancel()
        watching = []
        if let clock { player.removeTimeObserver(clock) }
        clock = nil
        player.replaceCurrentItem(with: nil)
        forgetRemote()
        Task {
            await save()
            await leavePieces()
        }
    }

    private func leavePieces() async {
        guard let key = pieces?.key else { return }
        pieces = nil
        try? await server.endPieces(key: key)
    }

    // Headphones, the lock screen and Control Center

    @ObservationIgnored private var targets: [(MPRemoteCommand, Any)] = []

    private func useRemote() {
        let center = MPRemoteCommandCenter.shared()
        center.skipForwardCommand.preferredIntervals = [30]
        center.skipBackwardCommand.preferredIntervals = [10]
        let answers: [(MPRemoteCommand, @MainActor (Playing) -> Void)] = [
            (center.togglePlayPauseCommand, { $0.toggle() }),
            (center.playCommand, { if $0.isPaused { $0.toggle() } }),
            (center.pauseCommand, { if !$0.isPaused { $0.toggle() } }),
            (center.skipForwardCommand, { $0.skip(30) }),
            (center.skipBackwardCommand, { $0.skip(-10) }),
        ]
        targets = answers.map { command, answer in
            (command, command.addTarget { [weak self] _ in
                Task { @MainActor in if let self { answer(self) } }
                return .success
            })
        }
    }

    private func forgetRemote() {
        for (command, target) in targets { command.removeTarget(target) }
        targets = []
        MPNowPlayingInfoCenter.default().nowPlayingInfo = nil
    }

    private func tell() {
        guard let item = film?.item else { return }
        MPNowPlayingInfoCenter.default().nowPlayingInfo = [
            MPMediaItemPropertyTitle: item.title,
            MPMediaItemPropertyPlaybackDuration: length,
            MPNowPlayingInfoPropertyElapsedPlaybackTime: time,
            MPNowPlayingInfoPropertyPlaybackRate: isPaused ? 0 : 1,
        ]
    }
}

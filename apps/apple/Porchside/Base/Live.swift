import Foundation
import PorchsideCore

/// A connection that stays open, for terminals and screens.
final class Live {
    enum News {
        case open
        case text(String)
        case data(Data)
        /// Whether it was open at all.
        case closed(wasOpen: Bool)
    }

    private let task: URLSessionWebSocketTask
    private let opening = Opening()

    init?(_ address: String, headers: [Header]) {
        guard var request = URLRequest(address, headers: headers) else { return nil }
        // Someone may look at a screen for hours without touching anything.
        request.timeoutInterval = 60 * 60 * 24 * 7
        task = Connection.shared.session.webSocketTask(with: request)
        task.maximumMessageSize = 256 << 20
        task.delegate = opening
    }

    /// Opens it, and tells everything that happens until it ends.
    func follow(_ tell: @escaping (News) async -> Void) async {
        let greeting = Task { [opening] in
            for await _ in opening.news { await tell(.open) }
        }
        task.resume()
        let alarm = Task { [task, opening] in
            try? await Task.sleep(for: .seconds(45))
            guard !Task.isCancelled else { return }
            if !opening.isOpen { return task.cancel() }
            // Notices when the way there is gone.
            while !Task.isCancelled {
                try? await Task.sleep(for: .seconds(20))
                let answer = Task { try await task.ping() }
                let late = Task {
                    try await Task.sleep(for: .seconds(20))
                    answer.cancel()
                    task.cancel()
                }
                guard (try? await answer.value) != nil else { return task.cancel() }
                late.cancel()
            }
        }
        defer {
            alarm.cancel()
            greeting.cancel()
        }
        while !Task.isCancelled {
            guard let message = try? await task.receive() else { break }
            switch message {
            case let .string(text): await tell(.text(text))
            case let .data(data): await tell(.data(data))
            @unknown default: break
            }
        }
        await tell(.closed(wasOpen: opening.isOpen))
    }

    func send(_ text: String) { task.send(.string(text)) { _ in } }
    func send(_ data: Data) { task.send(.data(data)) { _ in } }
    func close() { task.cancel(with: .goingAway, reason: nil) }

    private nonisolated final class Opening: NSObject, URLSessionWebSocketDelegate, @unchecked Sendable {
        let news: AsyncStream<Void>
        private let tell: AsyncStream<Void>.Continuation
        private let lock = NSLock()
        private var open = false

        var isOpen: Bool { lock.withLock { open } }

        override init() {
            (news, tell) = AsyncStream.makeStream()
            super.init()
        }

        func urlSession(_ session: URLSession, webSocketTask: URLSessionWebSocketTask, didOpenWithProtocol protocol: String?) {
            lock.withLock { open = true }
            tell.yield()
            tell.finish()
        }
    }
}

nonisolated extension URLSessionWebSocketTask {
    func ping() async throws {
        try await withCheckedThrowingContinuation { (done: CheckedContinuation<Void, any Error>) in
            // It answers twice in some cases, for example when it is closed.
            let once = Once(done)
            sendPing { error in once.finish(error) }
        }
    }

    private final class Once: @unchecked Sendable {
        private let lock = NSLock()
        private var done: CheckedContinuation<Void, any Error>?

        init(_ done: CheckedContinuation<Void, any Error>) { self.done = done }

        func finish(_ error: (any Error)?) {
            let done = lock.withLock {
                defer { self.done = nil }
                return self.done
            }
            if let error { done?.resume(throwing: error) } else { done?.resume() }
        }
    }
}

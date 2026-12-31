import Foundation
import PorchsideCore

/// Sends the core's requests. It leaves cookies and redirects alone, because
/// the core looks after the sign-in.
nonisolated final class Connection: Http {
    static let shared = Connection()

    let session: URLSession

    init() {
        let setup = URLSessionConfiguration.ephemeral
        setup.httpCookieStorage = nil
        setup.httpShouldSetCookies = false
        setup.urlCache = nil
        session = URLSession(configuration: setup, delegate: StayHere(), delegateQueue: nil)
    }

    func send(request: HttpRequest) async throws -> HttpResponse {
        guard var asked = URLRequest(request.address, headers: request.headers) else {
            throw HttpError.NoAnswer
        }
        asked.httpMethod = request.method
        asked.httpBody = request.body
        asked.timeoutInterval = Double(request.seconds)
        do {
            let (body, answer) = try await session.data(for: asked)
            guard let answer = answer as? HTTPURLResponse else { throw HttpError.NoAnswer }
            let headers = answer.allHeaderFields.compactMap { name, value in
                (name as? String).map { Header(name: $0, value: "\(value)") }
            }
            return HttpResponse(status: UInt16(answer.statusCode), headers: headers, body: body)
        } catch let error as URLError where Self.untrusted.contains(error.code) {
            throw HttpError.Untrusted
        } catch {
            throw HttpError.NoAnswer
        }
    }

    private static let untrusted: Set<URLError.Code> = [
        .serverCertificateUntrusted, .serverCertificateHasBadDate, .serverCertificateHasUnknownRoot,
        .serverCertificateNotYetValid, .secureConnectionFailed,
    ]
}

/// The sign-in must not follow a redirect to somewhere else.
nonisolated final class StayHere: NSObject, URLSessionTaskDelegate {
    func urlSession(
        _ session: URLSession, task: URLSessionTask, willPerformHTTPRedirection response: HTTPURLResponse,
        newRequest request: URLRequest, completionHandler: @escaping @Sendable (URLRequest?) -> Void
    ) {
        completionHandler(nil)
    }
}

nonisolated extension URLRequest {
    init?(_ address: String, headers: [Header]) {
        guard let url = URL(string: address) else { return nil }
        self.init(url: url)
        for header in headers {
            setValue(header.value, forHTTPHeaderField: header.name)
        }
    }
}

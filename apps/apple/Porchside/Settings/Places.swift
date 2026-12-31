import PorchsideCore
import SwiftUI

/// Everywhere someone is signed in, and how other phones and TVs get in.
struct Places: View {
    @Environment(Home.self) private var home
    @State private var places: [Place] = []
    @State private var sheet: Sheet?

    private enum Sheet: Identifiable {
        case phone, tv

        var id: Self { self }
    }

    var body: some View {
        PartPage(title: "Phones and TVs", text: "Everywhere you're signed in. Sign out what you don't have any more.", load: load) {
            HStack(spacing: Space.gap) {
                Button("Add a phone") { sheet = .phone }.buttonStyle(.main)
                Button("Add a TV") { sheet = .tv }.buttonStyle(.main)
            }
        } content: {
            ForEach(places, id: \.id) { place in
                let name = place.name.isEmpty ? "A browser" : place.name
                PartCard(name: name, about: place.here ? "This one" : place.usedAt > 0 ? "Last used \(date(place.usedAt))" : "") {
                    if !place.here {
                        RemoveButton(name: "Sign out \(name)", question: "Sign out \(name)?", text: "Whoever uses it has to sign in again.", action: "Sign out") {
                            try await home.server.signOutPlace(id: place.id)
                            try await load()
                        }
                    }
                }
            }
        }
        .paper(item: $sheet, onDismiss: { Task { await home.attempt(load) } }) { sheet in
            switch sheet {
            case .phone: AddPhone()
            case .tv: LinkTv()
            }
        }
    }

    private func load() async throws { places = try await home.server.places() }
}

private struct AddPhone: View {
    @Environment(Home.self) private var home
    @Environment(\.dismiss) private var dismiss
    @State private var rows: [String] = []
    @State private var problem = ""

    var body: some View {
        Paper(title: "Add a phone") {
            Text("Open the camera on the phone or tablet, and point it at this picture. It is signed in as you then.").foregroundStyle(.muted)
            ProblemText(text: problem)
            if !rows.isEmpty {
                Squares(rows: rows).frame(maxWidth: Space.gap * 22).frame(maxWidth: .infinity)
                Text("Don't show this to anyone else. It works once, and for five minutes.").font(.footnote).foregroundStyle(.muted)
            }
            Button("Done") { dismiss() }.buttonStyle(.main)
        }
        .task {
            while !Task.isCancelled {
                do {
                    let offer = try await home.server.offer()
                    (rows, problem) = (offer.squares, "")
                    try await Task.sleep(for: .seconds(max(20, Double(offer.seconds) - 20)))
                } catch is CancellationError {
                    return
                } catch {
                    (rows, problem) = ([], home.words(for: error))
                    return
                }
            }
        }
    }
}

struct LinkTv: View {
    @State var code = ""
    @Environment(Home.self) private var home
    @Environment(\.dismiss) private var dismiss
    @State private var found: Asking?
    @State private var done = ""

    var body: some View {
        Paper(title: "Add a TV") {
            if !done.isEmpty {
                Text(done).accessibilityIdentifier("linked")
                Button("Done") { dismiss() }.buttonStyle(.main)
            } else if let found {
                Text("Sign in **\(found.name)** as you? It can then use everything that you can use here.")
                Text("Only say yes if you see \(Text(code.uppercased()).font(.system(.body, design: .monospaced)).bold()) on your own screen right now. If someone sent you this code, say no.")
                    .font(.callout)
                    .padding(Space.inset)
                    .background(.softLeaf, in: .rect(cornerRadius: Space.round * 0.7))
                if !found.near {
                    Text("It isn't in the same network as you. It asks from \(found.address).").foregroundStyle(.muted)
                }
                WorkButton("Yes, sign it in") {
                    try await home.server.answerCode(code: code, allow: true)
                    done = "\(found.name) is signed in now."
                }
                Button("No") {
                    Task {
                        await home.attempt { try await home.server.answerCode(code: code, allow: false) }
                        done = "It stays signed out."
                    }
                }
                .frame(maxWidth: .infinity, minHeight: 44)
            } else {
                Text("Open Porchside on the TV. It shows a code with six letters and numbers.").foregroundStyle(.muted)
                Field("ABC-123", text: $code)
                    .font(.system(.title3, design: .monospaced))
                    .textInputAutocapitalization(.characters)
                    .accessibilityLabel("Code")
                    .accessibilityIdentifier("tv code")
                WorkButton("Next") { found = try await home.server.lookAtCode(code: code) }.disabled(code.count < 6)
            }
        }
        .task {
            guard !code.isEmpty else { return }
            await home.attempt { found = try await home.server.lookAtCode(code: code) }
        }
    }
}

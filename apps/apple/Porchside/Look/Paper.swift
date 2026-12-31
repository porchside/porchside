import SwiftUI

/// A form that comes up over a page.
struct Paper<Content: View>: View {
    let title: String
    @ViewBuilder let content: Content
    @Environment(\.dismiss) private var dismiss

    var body: some View {
        NavigationStack {
            ScrollView {
                VStack(alignment: .leading, spacing: Space.gap) {
                    #if os(tvOS)
                    Text(title).font(.pageTitle)
                    #endif
                    content
                }
                .padding(Space.gap * 1.5)
                .frame(maxWidth: Space.gap * 42, alignment: .leading)
                .frame(maxWidth: .infinity)
            }
            .background(.ground)
            #if os(iOS)
            .navigationTitle(title)
            .navigationBarTitleDisplayMode(.inline)
            .scrollDismissesKeyboard(.interactively)
            .toolbar {
                ToolbarItem(placement: .cancellationAction) {
                    Button("Close", systemImage: "xmark") { dismiss() }
                }
            }
            #endif
        }
        .foregroundStyle(.ink)
    }
}

/// A button that does something, and says what went wrong.
struct WorkButton: View {
    let title: String
    var busy: String?
    let work: () async throws -> Void
    @Environment(Home.self) private var home
    @State private var problem = ""
    @State private var isBusy = false

    init(_ title: String, busy: String? = nil, work: @escaping () async throws -> Void) {
        self.title = title
        self.busy = busy
        self.work = work
    }

    var body: some View {
        ProblemText(text: problem)
        Button(isBusy ? busy ?? title : title) {
            isBusy = true
            problem = ""
            Task {
                do { try await work() } catch { problem = home.words(for: error) }
                isBusy = false
            }
        }
        .buttonStyle(.main)
        .disabled(isBusy)
    }
}

/// A name for what is below it.
struct Labelled<Content: View>: View {
    let title: String
    var hint = ""
    @ViewBuilder let content: Content

    init(_ title: String, hint: String = "", @ViewBuilder content: () -> Content) {
        self.title = title
        self.hint = hint
        self.content = content()
    }

    var body: some View {
        VStack(alignment: .leading, spacing: Space.inset * 0.5) {
            Text(title).font(.subheadline.weight(.semibold))
            content
            if !hint.isEmpty { Text(hint).font(.footnote).foregroundStyle(.muted) }
        }
    }
}

/// Something to run on another computer.
struct Command: View {
    let text: String

    var body: some View {
        HStack(alignment: .top) {
            Text(text)
                .font(.system(.footnote, design: .monospaced))
                .frame(maxWidth: .infinity, alignment: .leading)
            #if os(iOS)
            Button("Copy", systemImage: "doc.on.doc") { UIPasteboard.general.string = text }
                .labelStyle(.iconOnly)
                .frame(minWidth: 44, minHeight: 32)
            #endif
        }
        .padding(Space.inset)
        .background(.backdrop, in: .rect(cornerRadius: Space.round * 0.7))
        #if os(iOS)
        .textSelection(.enabled)
        #endif
    }
}

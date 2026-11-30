import SwiftUI

/// What a list shows with nothing in it: the mascot (or another figure) over a 15pt title and a footnote, with at most one
/// action. Put it in a `GroupCard` for an empty group, or alone on a screen.
@MainActor
public struct EmptyState<Figure: View>: View {
    let title: String
    let detail: String?
    let actionTitle: String?
    let action: (() -> Void)?
    let figure: Figure

    public init(_ title: String, detail: String? = nil, actionTitle: String? = nil, action: (() -> Void)? = nil, @ViewBuilder figure: () -> Figure) {
        self.title = title
        self.detail = detail
        self.actionTitle = actionTitle
        self.action = action
        self.figure = figure()
    }

    public var body: some View {
        VStack(spacing: 0) {
            figure.padding(.bottom, 10)
            Text(title).font(TextStyle.rowTitle.weight(.semibold).font).foregroundStyle(Palette.text.color)
            if let detail {
                Text(detail).textStyle(.footnote).foregroundStyle(Palette.text2.color).multilineTextAlignment(.center).padding(.top, Space.xs)
            }
            if let actionTitle, let action {
                Button(actionTitle, action: action).buttonStyle(.action(.secondary, size: .small)).padding(.top, Space.m)
            }
        }
        .frame(maxWidth: .infinity)
    }
}

extension EmptyState where Figure == Mascot {
    public init(_ title: String, mood: Mascot.Mood = .waiting, detail: String? = nil, actionTitle: String? = nil, action: (() -> Void)? = nil) {
        self.init(title, detail: detail, actionTitle: actionTitle, action: action) { Mascot(mood, size: 72) }
    }
}

extension EmptyState where Figure == EmptyView {
    public init(_ title: String, detail: String? = nil, actionTitle: String? = nil, action: (() -> Void)? = nil) {
        self.init(title, detail: detail, actionTitle: actionTitle, action: action) { EmptyView() }
    }
}

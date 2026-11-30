import SwiftUI

/// A pushed screen's top bar: 52pt, round buttons at the edges and the title centred between them. Put it in place of
/// the system bar with `topBar(_:)`.
@MainActor
public struct TopBar<Leading: View, Center: View, Trailing: View>: View {
    let leading: Leading
    let center: Center
    let trailing: Trailing

    public init(@ViewBuilder leading: () -> Leading, @ViewBuilder center: () -> Center, @ViewBuilder trailing: () -> Trailing) {
        self.leading = leading()
        self.center = center()
        self.trailing = trailing()
    }

    public var body: some View {
        HStack(spacing: Space.s) {
            leading
            // A plain frame on an empty centre vanishes with it, and the buttons would drift to the middle.
            Color.clear.overlay { center }
            HStack(spacing: Space.s) { trailing }
        }
        .padding(.horizontal, Space.l)
        .frame(height: 52)
    }
}

extension TopBar where Leading == BackButton {
    public init(@ViewBuilder center: () -> Center, @ViewBuilder trailing: () -> Trailing) {
        self.init(leading: { BackButton() }, center: center, trailing: trailing)
    }
}

extension TopBar where Leading == BackButton, Trailing == EmptyView {
    public init(@ViewBuilder center: () -> Center) {
        self.init(leading: { BackButton() }, center: center, trailing: { EmptyView() })
    }
}

extension TopBar where Leading == BackButton, Center == EmptyView, Trailing == EmptyView {
    /// Back alone.
    public init() {
        self.init(leading: { BackButton() }, center: { EmptyView() }, trailing: { EmptyView() })
    }
}

extension View {
    /// Hides the system bar and draws `bar` where it was.
    public func topBar<Bar: View>(@ViewBuilder _ bar: () -> Bar) -> some View {
        let bar = bar()
        return safeAreaInset(edge: .top, spacing: 0) { bar }.hidesNavigationBar()
    }
}

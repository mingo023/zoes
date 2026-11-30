import DesignSystem
import SwiftUI

/// The design's top bar for the PR screens: a round Back, a centred title with a quieter line under it, and a control at
/// the end. The system bar stays hidden, so the bar looks the same wherever the screen is shown.
@MainActor
struct PrTopBar<Subtitle: View, Trailing: View>: View {
    let title: String?
    let subtitle: Subtitle
    let trailing: Trailing
    @Environment(\.dismiss) private var dismiss

    init(title: String? = nil, @ViewBuilder subtitle: () -> Subtitle, @ViewBuilder trailing: () -> Trailing) {
        self.title = title
        self.subtitle = subtitle()
        self.trailing = trailing()
    }

    var body: some View {
        ZStack {
            if let title {
                VStack(spacing: Space.xxs) {
                    Text(title).font(TextStyle.rowTitle.weight(.semibold).font).foregroundStyle(Palette.text.color).lineLimit(1)
                    subtitle.font(Typography.meta).foregroundStyle(Palette.text2.color).lineLimit(1)
                }
                .padding(.horizontal, 52)
            }
            HStack(spacing: Space.s) {
                CircleButton(.chevronLeft, label: "Back") { dismiss() }
                Spacer(minLength: 0)
                trailing
            }
        }
        .padding(.horizontal, Space.l)
        .frame(height: 52)
    }
}

extension PrTopBar where Subtitle == EmptyView, Trailing == EmptyView {
    init(title: String? = nil) {
        self.init(title: title, subtitle: { EmptyView() }, trailing: { EmptyView() })
    }
}

extension PrTopBar where Trailing == EmptyView {
    init(title: String, @ViewBuilder subtitle: () -> Subtitle) {
        self.init(title: title, subtitle: subtitle, trailing: { EmptyView() })
    }
}

extension View {
    /// Hides the system bar and draws `bar` in its place.
    func prTopBar<Bar: View>(_ bar: Bar) -> some View {
        hidesNavigationBar().safeAreaInset(edge: .top, spacing: 0) { bar }
    }

    @ViewBuilder
    func hidesNavigationBar() -> some View {
        #if os(iOS)
            toolbar(.hidden, for: .navigationBar).background(SwipeBackKeeper())
        #else
            self
        #endif
    }
}

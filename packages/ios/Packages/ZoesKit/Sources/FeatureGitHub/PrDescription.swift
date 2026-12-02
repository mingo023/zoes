import DesignSystem
import MarkdownView
import SwiftUI

/// The PR's description as markdown, cut short with a fade until Show more opens it.
@MainActor
struct PrDescription: View {
    let markdown: String
    @State private var open: Bool
    @State private var full: CGFloat = 0
    @ScaledMetric(relativeTo: .body) private var limit: CGFloat = 132
    @Environment(\.openURL) private var openURL

    init(_ markdown: String, open: Bool = false) {
        self.markdown = markdown
        _open = State(initialValue: open)
    }

    /// The text is taller than the cut, so there is more to show.
    nonisolated static func overflows(full: CGFloat, limit: CGFloat) -> Bool { full > limit + 1 }

    var body: some View {
        let overflows = Self.overflows(full: full, limit: limit)
        VStack(alignment: .leading, spacing: Space.s) {
            MarkdownView(markdown, style: .compact) { link in
                if case .web(let url) = link { openURL(url) }
            }
            .frame(maxWidth: .infinity, alignment: .leading)
            .background(GeometryReader { Color.clear.preference(key: FullHeight.self, value: $0.size.height) })
            .onPreferenceChange(FullHeight.self) { full = $0 }
            .frame(maxHeight: open || !overflows ? nil : limit, alignment: .top)
            .clipped()
            .overlay(alignment: .bottom) {
                if overflows && !open {
                    LinearGradient(colors: [Palette.bg.color.opacity(0), Palette.bg.color], startPoint: .top, endPoint: .bottom).frame(height: 40).allowsHitTesting(false)
                }
            }
            if overflows {
                Button {
                    Haptics.tap()
                    withAnimation(.snappy(duration: 0.25)) { open.toggle() }
                } label: {
                    HStack(spacing: Space.xs) {
                        Text(open ? "Show less" : "Show more")
                        Icon.chevronDown.image(size: 12).rotationEffect(.degrees(open ? 180 : 0))
                    }
                    .font(.system(size: 14, weight: .semibold))
                    .foregroundStyle(Palette.text.color)
                    .frame(minHeight: 36)
                    .contentShape(Rectangle())
                }
                .buttonStyle(.plain)
            }
        }
    }
}

private struct FullHeight: PreferenceKey {
    static let defaultValue: CGFloat = 0

    static func reduce(value: inout CGFloat, nextValue: () -> CGFloat) {
        value = max(value, nextValue())
    }
}

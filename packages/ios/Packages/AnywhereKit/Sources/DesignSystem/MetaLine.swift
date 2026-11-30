import SwiftUI

/// A row's second line: parts in `text2` joined by "·" in `text3`. "F Ferry · ⑂ fix/wallet-retry · 2m".
@MainActor
public struct MetaLine: View {
    public enum Part: Hashable, Sendable {
        /// The project's initial chip and its name.
        case project(String)
        /// A branch icon and the branch, in mono.
        case branch(String)
        case text(String)
        /// A path or other mono text.
        case mono(String)
        /// An icon alone: pinned, threads.
        case icon(Icon)
    }

    let parts: [Part]

    public init(_ parts: [Part]) {
        self.parts = parts
    }

    public var body: some View {
        HStack(spacing: 5) {
            ForEach(Array(parts.enumerated()), id: \.offset) { index, part in
                if index > 0, !Self.joinsBare(parts[index - 1]) { Text("·").foregroundStyle(Palette.text3.color) }
                view(part)
            }
        }
        .font(Typography.meta)
        .foregroundStyle(Palette.text2.color)
        .lineLimit(1)
    }

    /// An icon leads the next part without a separator, as the pinned mark does.
    nonisolated static func joinsBare(_ part: Part) -> Bool {
        if case .icon = part { return true }
        return false
    }

    @ViewBuilder
    private func view(_ part: Part) -> some View {
        switch part {
        case .project(let name):
            HStack(spacing: 5) {
                ProjectInitial(name)
                Text(name)
            }
            .layoutPriority(1)
        case .branch(let branch):
            HStack(spacing: 3) {
                Icon.branch.image(size: 11).foregroundStyle(Palette.text3.color)
                Text(branch).font(Typography.branch).truncationMode(.middle)
            }
        case .text(let text):
            Text(text).layoutPriority(1)
        case .mono(let text):
            Text(text).font(Typography.branch).truncationMode(.middle)
        case .icon(let icon):
            icon.image(size: 11).font(.system(size: 10)).foregroundStyle(Palette.text3.color)
        }
    }
}

/// A diff's line counts: "+45 −2", green and red in mono.
@MainActor
public struct DiffStat: View {
    let added: Int
    let removed: Int

    public init(added: Int, removed: Int) {
        self.added = added
        self.removed = removed
    }

    public var body: some View {
        HStack(spacing: 5) {
            Text("+\(added)").foregroundStyle(Palette.green.color)
            Text("-\(removed)").foregroundStyle(Palette.red.color)
        }
        .font(Typography.diffStat)
        .accessibilityElement()
        .accessibilityLabel("\(added) added, \(removed) removed")
    }
}

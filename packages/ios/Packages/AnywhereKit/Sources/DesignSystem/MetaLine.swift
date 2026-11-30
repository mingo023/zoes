import SwiftUI

@MainActor
public struct MetaLine: View {
    public enum Part: Hashable, Sendable {
        case project(String)
        case branch(String)
        case text(String)
        case mono(String)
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

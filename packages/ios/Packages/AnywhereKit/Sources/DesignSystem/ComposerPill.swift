import Domain
import SwiftUI

/// A setting in the composer's bar (4.14): 32pt, fully rounded, neutral fill; a leading mark or icon, its words, and a
/// chevron while it opens a menu. Open, it rings in ink on `surface` (tap again to close); read-only, it drops the fill
/// and chevron for a hairline. `surface` gives the bordered white look of the place and branch pills under the composer.
@MainActor
public struct ComposerPill<Leading: View>: View {
    public enum State: Hashable, Sendable {
        case closed, open, readOnly
    }

    let title: String?
    let detail: String?
    let mono: Bool
    let state: State
    let surface: Bool
    let leading: Leading

    public init(_ title: String? = nil, detail: String? = nil, mono: Bool = false, state: State = .closed, surface: Bool = false, @ViewBuilder leading: () -> Leading) {
        self.title = title
        self.detail = detail
        self.mono = mono
        self.state = state
        self.surface = surface
        self.leading = leading()
    }

    public var body: some View {
        HStack(spacing: 5) {
            leading
            if let title {
                Text("\(Text(verbatim: title))\(Text(verbatim: detail == nil ? "" : Self.dot).foregroundStyle(Palette.text3.color))\(Text(verbatim: detail ?? ""))")
                    .font(mono ? .system(size: 12, weight: .medium, design: .monospaced) : Typography.pill)
                    .foregroundStyle((state == .readOnly ? Palette.text2 : Palette.text).color)
                    .lineLimit(1)
            }
            if state != .readOnly {
                Image(systemName: state == .open ? "chevron.up" : "chevron.down")
                    .font(.system(size: 9, weight: .semibold))
                    .foregroundStyle(Palette.text3.color)
                    .padding(.leading, 1)
            }
        }
        .padding(.leading, 8)
        .padding(.trailing, state == .readOnly ? 10 : 8)
        .frame(height: 32)
        .background(background, in: Capsule(style: .circular))
        .overlay { border }
        .contentShape(Capsule(style: .circular))
    }

    /// The separator inside "Opus 5.5 · High".
    nonisolated static var dot: String { " · " }

    private var background: Color {
        switch state {
        case .open: Palette.surface.color
        case .readOnly: .clear
        case .closed: (surface ? Palette.surface : Palette.fill).color
        }
    }

    @ViewBuilder
    private var border: some View {
        switch state {
        case .open: Capsule(style: .circular).strokeBorder(Palette.text.color, lineWidth: 1.5)
        case .readOnly: Capsule(style: .circular).strokeBorder(Palette.line.color, lineWidth: Border.width)
        case .closed: if surface { Capsule(style: .circular).strokeBorder(Palette.line.color, lineWidth: Border.width) }
        }
    }
}

extension ComposerPill where Leading == AnyView {
    /// A pill led by an `Icon`: Edits, Worktree.
    public init(_ title: String?, icon: Icon?, mono: Bool = false, state: State = .closed, surface: Bool = false) {
        self.init(title, mono: mono, state: state, surface: surface) {
            AnyView(icon.map { $0.image(size: 13).font(.system(size: 12, weight: .medium)).foregroundStyle(Palette.text.color) })
        }
    }
}

/// The model pill: the agent's 16pt tile, then "model · effort", shortening to fit the composer: "Opus 5.5 · High" →
/// "Opus 5.5" → the mark alone. With no model it shows the effort alone ("Medium"); with neither, the mark alone.
@MainActor
public struct ModelPill: View {
    let provider: String
    let model: String?
    let effort: String?
    let state: ComposerPill<AgentTile>.State

    public init(provider: String, model: String?, effort: String?, state: ComposerPill<AgentTile>.State = .closed) {
        self.provider = provider
        self.model = model
        self.effort = effort
        self.state = state
    }

    public var body: some View {
        ViewThatFits(in: .horizontal) {
            ForEach(Array(Self.widths(model: model, effort: effort).enumerated()), id: \.offset) { _, words in
                ComposerPill(words.title, detail: words.detail, state: state) { AgentTile(provider, size: 16) }
            }
        }
        .accessibilityElement(children: .ignore)
        .accessibilityLabel([AgentName.full(provider), model, effort].compactMap(\.self).joined(separator: ", "))
    }

    /// The pill's words from widest to narrowest; the effort drops first.
    nonisolated static func widths(model: String?, effort: String?) -> [(title: String?, detail: String?)] {
        switch (model, effort) {
        case (let model?, let effort?): [(model, effort), (model, nil), (nil, nil)]
        case (let model?, nil): [(model, nil), (nil, nil)]
        case (nil, let effort?): [(effort, nil), (nil, nil)]
        case (nil, nil): [(nil, nil)]
        }
    }
}

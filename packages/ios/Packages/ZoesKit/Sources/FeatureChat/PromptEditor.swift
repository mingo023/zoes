import ChatModel
import DesignSystem
import SwiftUI

/// The composer's text as its bubble will show it: skills and files as chips, links underlined, code in mono, quote lines
/// dimmed. Only attributes change, so `text` stays the plain draft that's sent. `caret` is the insertion point in UTF-8
/// bytes; setting it moves the caret.
@available(iOS 26, macOS 26, *)
@MainActor
struct PromptEditor: View {
    @Binding var text: String
    @Binding var caret: Int?
    @State private var shown = AttributedString()
    @State private var selection = AttributedTextSelection()
    @State private var styledFor: String?
    /// The text view's own margin above and below the text.
    static let inset: CGFloat = 8

    var body: some View {
        TextEditor(text: $shown, selection: $selection)
            .scrollContentBackground(.hidden)
            .onAppear { load(text) }
            .onChange(of: shown) { _, new in
                let plain = String(new.characters)
                if plain != text { text = plain }
                // The editor rewrites attributes as it goes, so restyle on a text change only, or the two never settle.
                guard plain != styledFor else { return }
                styledFor = plain
                shown.transform(updating: &selection) { $0 = Self.styled($0) }
            }
            .onChange(of: text) { _, new in
                if String(shown.characters) != new { load(new) }
            }
            .onChange(of: selection) { _, new in
                let at = Self.offset(new, in: shown)
                if at != caret { caret = at }
            }
            .onChange(of: caret) { _, new in
                guard let new, new != Self.offset(selection, in: shown) else { return }
                selection = AttributedTextSelection(insertionPoint: Self.index(new, in: shown))
            }
    }

    private func load(_ plain: String) {
        styledFor = plain
        shown = Self.styled(AttributedString(plain))
        selection = AttributedTextSelection(insertionPoint: Self.index(caret ?? plain.utf8.count, in: shown))
    }

    private typealias Scope = AttributeScopes.SwiftUIAttributes

    static func styled(_ s: AttributedString) -> AttributedString {
        var out = s
        let plain = String(s.characters)
        let all = out.startIndex..<out.endIndex
        out[all][Scope.FontAttribute.self] = ChatFont.bubble
        out[all].lineHeight = .exact(points: BubbleBody.lineHeight)
        out[all][Scope.ForegroundColorAttribute.self] = Palette.text.color
        out[all][Scope.BackgroundColorAttribute.self] = nil
        out[all][Scope.UnderlineStyleAttribute.self] = nil
        func range(_ r: Range<Int>) -> Range<AttributedString.Index> { index(r.lowerBound, in: out)..<index(r.upperBound, in: out) }
        for line in Bubble.quoteLines(plain) {
            out[range(line)][Scope.ForegroundColorAttribute.self] = Palette.text2.color
            out[range(line.lowerBound..<line.lowerBound + Bubble.quoteMark)][Scope.ForegroundColorAttribute.self] = Palette.text3.color
        }
        for span in Bubble.spans(plain) {
            let r = range(span.range)
            switch span.kind {
            case .command, .mention:
                out[r][Scope.FontAttribute.self] = .system(size: PromptStyle.chipSize, weight: .medium, design: .monospaced)
                out[r][Scope.ForegroundColorAttribute.self] = Palette.accent.color
                out[r][Scope.BackgroundColorAttribute.self] = Palette.accentBackground.color
            case .code:
                out[r][Scope.FontAttribute.self] = .system(size: PromptStyle.codeSize, design: .monospaced)
                out[r][Scope.BackgroundColorAttribute.self] = Palette.text.color.opacity(PromptStyle.codeOpacity)
            case .link:
                out[r][Scope.ForegroundColorAttribute.self] = Palette.accent.color
                out[r][Scope.UnderlineStyleAttribute.self] = .single
            case .plain:
                break
            }
        }
        return out
    }

    private static func index(_ offset: Int, in s: AttributedString) -> AttributedString.Index {
        s.utf8.index(s.utf8.startIndex, offsetBy: min(offset, s.utf8.count))
    }

    private static func offset(_ selection: AttributedTextSelection, in s: AttributedString) -> Int? {
        let end: AttributedString.Index? = switch selection.indices(in: s) {
        case .insertionPoint(let at): at
        case .ranges(let ranges): ranges.ranges.last?.upperBound
        }
        return end.map { s.utf8.distance(from: s.utf8.startIndex, to: $0) }
    }
}

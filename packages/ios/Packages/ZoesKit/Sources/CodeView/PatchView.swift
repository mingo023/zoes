import DesignSystem
import DiffModel
import SwiftUI

/// One file's changes in a list of files: as tall as its rows, for the list to scroll. A tap picks a line and a long
/// press drags out more; a tap on folded lines asks for them.
@MainActor
public struct PatchView: View {
    let document: DiffDocument
    let width: CGFloat
    let wrap: Bool
    @Binding var pick: LinePick?
    let onHunk: (Int) -> Void
    @State private var cache = Cache()
    @State private var scrollX: CGFloat = 0
    @Environment(\.colorScheme) private var scheme
    @ScaledMetric(relativeTo: .footnote) private var rowHeight: CGFloat = 20
    @ScaledMetric(relativeTo: .footnote) private var size = CodeStyle.diffSize

    /// The rows and colours last cut, kept while neither the document nor the width changes.
    private final class Cache {
        var key: Key?
        var rows = CodeRows(lineCount: 0)
        var spans: DiffSpans?
    }

    private struct Key: Equatable {
        let document: DiffDocument
        let columns: Int?
    }

    public init(_ document: DiffDocument, width: CGFloat, wrap: Bool, pick: Binding<LinePick?>, onHunk: @escaping (Int) -> Void) {
        self.document = document
        self.width = width
        self.wrap = wrap
        _pick = pick
        self.onHunk = onHunk
    }

    public var body: some View {
        let gutter = DiffView.gutter(wraps: wrap, width: width, twoSided: DiffView.twoSided(document.lines))
        let (rows, spans) = cut(gutter)
        ScrollView(.horizontal) {
            VStack(alignment: .leading, spacing: 0) {
                ForEach(0..<DrawnRows.blocks(rows.count), id: \.self) { b in
                    DiffBlock(
                        lines: document.lines, digits: document.gutterDigits, rows: DrawnRows.range(b, count: rows.count), layout: rows, gutter: gutter,
                        wrap: wrap, minWidth: width, scrollX: scrollX, rowHeight: rowHeight, spans: spans, dark: scheme == .dark, picked: pick?.lines,
                        actions: actions)
                }
            }
            .reportsScrollX(in: "patch")
        }
        .coordinateSpace(name: "patch")
        .onPreferenceChange(ScrollX.self) { x in MainActor.assumeIsolated { scrollX = x } }
        .scrollDisabled(wrap)
        .scrollIndicators(.never)
    }

    private var actions: DiffActions {
        let lines = document.lines
        return DiffActions(
            tapped: { i in
                guard let i else { return }
                Haptics.tap()
                if lines[i].kind == .hunk {
                    onHunk(i)
                } else {
                    pick = pick?.lines.contains(i) == true ? nil : LinePick(i)
                }
            },
            pressed: { i in
                guard lines[i].kind != .hunk else { return }
                pick = LinePick(i)
                Haptics.tap()
            },
            dragged: { i in _ = pick?.drag(to: i) { LinePick.sameHunk(lines, $0, $1) } },
            handleMoved: { _, _ in }, handleEnded: {})
    }

    private func cut(_ gutter: CodeStyle.Gutter) -> (CodeRows, DiffSpans) {
        let columns = wrap ? max(Int((width - Space.xs - Space.m) / DrawnText.advance(size)) - CodeStyle.diffCodeStart(gutter, digits: document.gutterDigits), 8) : nil
        let key = Key(document: document, columns: columns)
        if cache.key == key, let spans = cache.spans { return (cache.rows, spans) }
        let folds = DiffView.folds(document)
        let rows =
            columns.map { CodeRows(document.lines.map { $0.kind == .hunk ? "" : $0.text }, columns: $0, limit: nil, foldedBefore: folds) }
            ?? CodeRows(lineCount: document.lines.count, foldedBefore: folds)
        let spans = cache.key?.document == document ? cache.spans ?? DiffSpans(document.lines, language: document.language) : DiffSpans(document.lines, language: document.language)
        cache.key = key
        cache.rows = rows
        cache.spans = spans
        return (rows, spans)
    }
}

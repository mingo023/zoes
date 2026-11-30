import DesignSystem
import DiffModel
import Domain
import SwiftUI
import Wire

/// What a row asks of the screen.
@MainActor
struct ChangeActions {
    let fold: (String) -> Void
    let stage: (_ paths: [String], _ staged: Bool) -> Void
    let stageAll: (ChangeSection) -> Void
    let discard: ([String]) -> Void
}

/// One line of the list: a section's header or a file, at a fixed height. Equal lines skip their body, so a status read
/// redraws only the rows that changed.
@MainActor
struct ChangeLineView: View, Equatable {
    let line: ChangeLine
    let mac: String
    let tree: String
    let chat: String?
    let folded: Bool
    /// A header's Stage All or Unstage All; nil while a filter hides rows it would still stage.
    let stageAll: String?
    /// A header's file count: the filter's matches, else the whole tree's.
    let count: Int
    /// Stage and Discard are offered; not while the Mac is offline.
    let writable: Bool
    /// A write is under way, so Stage All waits.
    let busy: Bool
    let swiped: SwipeOpen
    let actions: ChangeActions
    @ScaledMetric(relativeTo: .body) private var rowHeight: CGFloat = GitMetrics.fileRow

    nonisolated static func == (a: Self, b: Self) -> Bool {
        a.line == b.line && a.folded == b.folded && a.mac == b.mac && a.tree == b.tree && a.chat == b.chat && a.stageAll == b.stageAll
            && a.count == b.count && a.writable == b.writable && a.busy == b.busy
    }

    var body: some View {
        switch line.row {
        case .header(let section, _):
            ChangeSectionHeader(
                section: section, count: count, folded: folded, stageAll: stageAll, busy: busy, fold: { actions.fold(section.rawValue) },
                stage: { actions.stageAll(section) }
            )
            .padding(.top, Space.xl - Space.xs)
        case .folder:
            // The flat list the design shows has no folders; the model only makes them for a tree.
            EmptyView()
        case .file(let section, let f, _):
            NavigationLink(value: Route.diff(mac: mac, tree: tree, path: f.path, staged: section == .staged, chat: chat)) {
                FileRow(path: f.path, oldPath: f.oldPath, status: f.status, added: f.added, removed: f.removed, binary: f.binary == true)
                    .frame(maxHeight: .infinity)
                    .contentShape(Rectangle())
            }
            .buttonStyle(RowPress())
            .frame(height: rowHeight)
            .swipe(line.id, open: swiped, leading: stageAction(section, f), trailing: discardAction(section, f))
            .contextMenu {
                let staged = section == .staged
                if writable {
                    Button(staged ? "Unstage" : "Stage", systemImage: staged ? "minus.circle" : "plus.circle") { actions.stage([f.path], !staged) }
                    if !staged {
                        Button("Discard Changes…", systemImage: "arrow.uturn.backward", role: .destructive) { actions.discard([f.path]) }
                    }
                }
                Button("Copy Path", systemImage: "doc.on.doc") { Pasteboard.copy(f.path) }
            }
            .cell(line)
        }
    }

    private func stageAction(_ section: ChangeSection, _ f: GitFile) -> SwipeAction? {
        guard writable else { return nil }
        let staged = section == .staged
        return SwipeAction(title: staged ? "Unstage" : "Stage", tint: staged ? Token.fixed(0x5E5E59FF).color : Token.fixed(0x3D3D3AFF).color) {
            actions.stage([f.path], !staged)
        }
    }

    private func discardAction(_ section: ChangeSection, _ f: GitFile) -> SwipeAction? {
        guard writable, section == .changes else { return nil }
        return SwipeAction(title: "Discard", tint: Palette.redBar.color) { actions.discard([f.path]) }
    }
}

/// A grouped list's row press: the row greys while held.
private struct RowPress: ButtonStyle {
    func makeBody(configuration: Configuration) -> some View {
        configuration.label.background(configuration.isPressed ? Palette.press.color : .clear)
    }
}

enum Pasteboard {
    @MainActor static func copy(_ text: String) {
        #if os(iOS)
            UIPasteboard.general.string = text
        #else
            NSPasteboard.general.clearContents()
            NSPasteboard.general.setString(text, forType: .string)
        #endif
    }
}

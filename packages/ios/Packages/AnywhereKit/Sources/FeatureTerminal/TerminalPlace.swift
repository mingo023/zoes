import Wire

/// Where a new shell can open in a project: its main folder, a worktree, or a Local.
struct TerminalPlace: Identifiable, Hashable, Sendable {
    enum Kind: Hashable, Sendable {
        case main, worktree, local
    }

    let id: String
    /// The branch, else the worktree's or Local's name.
    let name: String
    let kind: Kind
    let cwd: String?
    let localId: String?

    /// "folder", "worktree" or "Local".
    var kindLabel: String {
        switch kind {
        case .main: "folder"
        case .worktree: "worktree"
        case .local: "Local"
        }
    }

    static func places(in project: Project, locals: [Local]) -> [TerminalPlace] {
        project.worktrees.map {
            TerminalPlace(id: $0.path, name: $0.branch.isEmpty ? $0.name : $0.branch, kind: $0.isMain ? .main : .worktree, cwd: $0.path, localId: nil)
        }
            + locals.filter { $0.project == project.path }.map {
                TerminalPlace(id: "local:" + $0.id, name: $0.name, kind: .local, cwd: nil, localId: $0.id)
            }
    }
}

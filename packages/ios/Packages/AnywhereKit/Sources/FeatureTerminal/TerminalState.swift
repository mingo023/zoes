import Wire

/// What a terminal's row says it is doing, from what pocketd lists.
enum TerminalState: Equatable {
    case working
    case idle
    case exited

    static let shells: Set<String> = ["zsh", "bash", "fish", "sh", "nu", "dash", "ksh", "tcsh", "pwsh"]

    /// A program in the foreground is working; an agent works when its session does; a bare shell is idle. pocketd lists no
    /// exit code or idle time, so those aren't told apart.
    static func of(_ terminal: Terminal, agentWorking: Bool) -> TerminalState {
        if terminal.exited == true { return .exited }
        if terminal.agentId != nil { return agentWorking ? .working : .idle }
        let program = String(terminal.title?.split(separator: " ").first ?? "").drop { $0 == "-" }
        return program.isEmpty || shells.contains(String(program)) ? .idle : .working
    }
}

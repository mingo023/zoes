import DesignSystem
import SwiftUI
import Wire

/// One terminal's row: what runs in it, where it is or the agent session it belongs to, and whether it is busy.
@MainActor
struct TerminalRow: View, Equatable {
    let terminal: Terminal
    /// The agent's title and provider, when one started the terminal.
    let agent: (title: String, provider: String)?
    let state: TerminalState
    /// Where the terminal is, under its project.
    let place: String

    var body: some View {
        GroupRow(terminal.title?.isEmpty == false ? terminal.title! : "Shell") {
            if let agent {
                AgentTile(agent.provider, size: 28)
            } else {
                RowIcon(.terminal)
            }
        } meta: {
            MetaLine((agent.map { [.text($0.title)] } ?? [.mono(place)]) + (state == .exited ? [.text("exited")] : []))
        } trailing: {
            StatusGlyph(state == .working ? .working : .idle)
        }
        .accessibilityElement(children: .combine)
    }

    nonisolated static func == (a: Self, b: Self) -> Bool {
        a.terminal == b.terminal && a.agent?.title == b.agent?.title && a.agent?.provider == b.agent?.provider && a.state == b.state && a.place == b.place
    }
}

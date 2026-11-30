import ChatModel
import CodeView
import DesignSystem
import SwiftUI
import Wire

/// A tool call as one line: its icon, verb, what it acted on and what it came to. Open, an edit shows its diff and any
/// other call its output.
@MainActor
struct ToolRow: View {
    let call: Call
    let tool: ToolSummary
    /// Still running after the work it was part of settled.
    let background: Bool
    let open: Bool
    let toggle: () -> Void

    private var failed: Bool { call.status == .failed }
    private var diff: (path: String, diff: FileDiff)? { failed ? nil : editDiff(call) }
    private var output: String? { call.output.flatMap { $0.allSatisfy(\.isWhitespace) ? nil : $0 } }
    private var opens: Bool { diff != nil || output != nil }

    var body: some View {
        VStack(alignment: .leading, spacing: 0) {
            Button {
                Haptics.tap()
                toggle()
            } label: {
                line.contentShape(Rectangle())
            }
            .buttonStyle(.plain)
            .disabled(!opens)
            if open, let diff {
                EditDiffView(path: diff.path, diff: diff.diff).toolCard()
            } else if open, let output {
                ToolOutput(command: tool.icon == .bash ? tool.arg : nil, lines: DetailLines.output(output), failed: failed).toolCard()
            }
        }
    }

    private var line: some View {
        HStack(spacing: Space.s) {
            tool.icon.image(size: 14).font(.system(size: 12, weight: .medium))
                .foregroundStyle((failed ? Palette.red : Palette.text2).color)
                .frame(width: 24, height: 24)
                .background(Palette.surface.color, in: RoundedRectangle(cornerRadius: 7, style: .continuous))
                .overlay(RoundedRectangle(cornerRadius: 7, style: .continuous).strokeBorder(Palette.line.color, lineWidth: Border.width))
            HStack(spacing: Space.s) {
                Text(tool.verb).fontWeight(.semibold).foregroundStyle(Palette.text.color).fixedSize()
                if !tool.arg.isEmpty {
                    Text(tool.arg).font(ChatFont.mono).foregroundStyle(Palette.text2.color).lineLimit(1).truncationMode(.tail)
                }
            }
            .shimmer(call.status == .running && !background)
            Spacer(minLength: Space.s)
            trailing
        }
        .font(ChatFont.tool)
        .frame(minHeight: 32)
    }

    private var trailing: some View {
        HStack(spacing: 6) {
            if background { Text("background").font(ChatFont.caption).foregroundStyle(Palette.text3.color) }
            switch tool.outcome {
            case .count(let text): Text(text).font(ChatFont.monoSmall).foregroundStyle(Palette.text3.color)
            case .diff(let added, let removed): DiffStat(added: added, removed: removed)
            case .none: EmptyView()
            }
            switch call.status {
            case .running where !background: RingSpinner(size: 12)
            case .failed: Image(systemName: "xmark.circle.fill").font(.system(size: 13)).foregroundStyle(Palette.red.color)
            case .ok where tool.icon == .bash: Seal(size: 13)
            default: EmptyView()
            }
            if opens {
                Image(systemName: open ? "chevron.down" : "chevron.right").font(.system(size: 10, weight: .semibold))
                    .foregroundStyle(Palette.text3.color).frame(width: 14)
            }
        }
        .fixedSize()
    }
}

/// What a call printed: a command's line first, then its first 24 lines, scrolling past 240 pt; red when it failed.
@MainActor
struct ToolOutput: View {
    let command: String?
    let lines: DetailLines
    let failed: Bool

    var body: some View {
        ScrollView {
            VStack(alignment: .leading, spacing: 0) {
                if let command { Text("$ \(command)").foregroundStyle(Palette.text.color) }
                Text(lines.lines.joined(separator: "\n")).foregroundStyle((failed ? Palette.red : Palette.text2).color)
                if let more = lines.moreLabel { Text(more).foregroundStyle(Palette.text3.color) }
            }
            .font(.system(size: 11.5, design: .monospaced))
            .lineSpacing(17 - 11.5 * 1.19)
            .textSelection(.enabled)
            .frame(maxWidth: .infinity, alignment: .leading)
            .padding(.horizontal, Space.m)
            .padding(.vertical, Space.s)
        }
        .frame(maxHeight: 240)
        .fixedSize(horizontal: false, vertical: true)
    }
}

extension View {
    /// The card a tool's diff or output opens in, under its line past the icon.
    func toolCard() -> some View {
        codeCard()
            .padding(.leading, 32)
            .padding(.top, 2)
            .padding(.bottom, Space.xs)
    }

    /// Code on its own card: the code background inside a hairline.
    func codeCard() -> some View {
        let shape = RoundedRectangle(cornerRadius: Radius.card, style: .continuous)
        return background(Palette.codeBackground.color, in: shape)
            .clipShape(shape)
            .overlay(shape.strokeBorder(Palette.line.color, lineWidth: Border.width))
    }
}

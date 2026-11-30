/// The lines of the hunk a thread is on, each with its place in the file.
enum HunkLines {
    struct Line: Hashable {
        let number: Int?
        let text: String
    }

    /// Numbers `lines` counting back from `line`, the thread's own, on the side it is on: removed lines have no place on
    /// the new side and added ones none on the old. Without a line none is numbered.
    static func numbered(_ lines: [String], endingAt line: Int?, left: Bool) -> [Line] {
        var next = line
        var out: [Line] = []
        for text in lines.reversed() {
            let onSide = text.hasPrefix(left ? "+" : "-") == false
            out.append(Line(number: onSide ? next : nil, text: text))
            if onSide { next = next.map { $0 - 1 } }
        }
        return out.reversed()
    }

    static func isAdded(_ text: String) -> Bool { text.hasPrefix("+") }

    static func isRemoved(_ text: String) -> Bool { text.hasPrefix("-") }
}

import Wire

/// How a bot's Soul screen words its code work, from `bot.list` alone.
public enum BotCodeWork {
    /// Label and value of each line; none for a bot whose list entry says nothing of its code work.
    public static func rows(_ bot: BotInfo) -> [(String, String)]? {
        guard let work = bot.codeWork else { return nil }
        var rows = [("New tickets land in", landing(work))]
        if work != "never" {
            if let project = bot.project, !project.isEmpty { rows.append(("Project", project.split(separator: "/").last.map(String.init) ?? project)) }
            if let open = bot.openAtOnce { rows.append(("Open at once", "At most \(open)")) }
        }
        return rows
    }

    static func landing(_ work: String) -> String {
        switch work {
        case "todo": "To do"
        case "queued": "Queued"
        default: "Never"
        }
    }
}

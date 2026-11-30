import DesignSystem
import Domain
import Stores
import Wire

/// What the model and effort picker and its pill show for an agent, over plain values. An agent's first stop,
/// "Default", leaves its effort unset; its models are only Claude's.
enum ModelPicks {
    static func levels(_ efforts: [String]) -> [String] {
        efforts.isEmpty ? [] : ["Default"] + efforts.map(levelName)
    }

    static func levelName(_ effort: String) -> String {
        effort == "xhigh" ? "Extra high" : effort.capitalized
    }

    /// The slider's stop for `effort`: the first when it is unset or not one the agent offers.
    static func level(of effort: String?, in efforts: [String]) -> Int {
        effort.flatMap { efforts.firstIndex(of: $0) }.map { $0 + 1 } ?? 0
    }

    static func effort(at level: Int, in efforts: [String]) -> String? {
        efforts.indices.contains(level - 1) ? efforts[level - 1] : nil
    }

    static func hint(level: Int, efforts: [String]) -> String? {
        guard level > 0 else { return "The agent picks" }
        switch effort(at: level, in: efforts) {
        case "low", "minimal": return "Quick, with little thinking"
        case "medium": return "Balanced speed and depth"
        case "high": return "Thinks deeper before answering"
        case "xhigh", "max": return "Thinks longest, slowest to answer"
        default: return nil
        }
    }

    static func models(_ provider: ProviderId) -> [ModelEffortPicker.Model] {
        let own = NewSessionDraft.models(provider)
        return own.isEmpty ? [] : [.init(id: "", name: "Default")] + own.map { .init(id: $0, name: modelName($0)) }
    }

    /// The pill's words: the model (or "Default" where the agent has models) and its effort, or the effort alone for an
    /// agent with no models. Nil when there is nothing to pick.
    static func pill(provider: ProviderId, model: String?, effort: String?, efforts: [String]) -> (title: String, detail: String?)? {
        let hasModels = !NewSessionDraft.models(provider).isEmpty
        guard hasModels || !efforts.isEmpty else { return nil }
        let level = effort.map(levelName)
        if hasModels { return (model.map(modelName) ?? "Default", level) }
        return (level ?? "Default", nil)
    }
}

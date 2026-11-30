import Wire

/// A menu of the new session sheet that is open.
enum NewSessionOpen: Hashable {
    case attach, agent, model, access, place, project
}

/// What the gallery sets on a new session sheet that its host can't hold: a menu already open, the agent, model and effort
/// picked, the branches and accounts pocketd would list, and "No project", which `LaunchSpec` has no way to start yet.
struct NewSessionPreview {
    var open: NewSessionOpen?
    var branches: BranchList?
    var accounts: [Account]?
    var noProject = false
    var provider: ProviderId?
    var model: String?
    var effort: String?
    /// The prompt takes focus, as it does on a phone; a rendered scene leaves it unfocused.
    var focuses = true
}

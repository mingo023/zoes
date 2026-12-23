import Wire

enum NewSessionOpen: Hashable {
    case attach, agent, model, effort, access
}

/// What the gallery sets that the host can't hold.
struct NewSessionPreview {
    var open: NewSessionOpen?
    var branches: BranchList?
    var accounts: [Account]?
    var provider: ProviderId?
    var model: String?
    var effort: String?
}

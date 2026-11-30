/// A project's folder on the Mac as its header shows it.
enum ProjectPath {
    /// "~/code/ferry" for a folder in a home directory, the path itself otherwise.
    static func short(_ path: String) -> String {
        let parts = path.split(separator: "/", omittingEmptySubsequences: true)
        guard parts.count >= 2, parts[0] == "Users" || parts[0] == "home" else { return path }
        return parts.count == 2 ? "~" : "~/" + parts.dropFirst(2).joined(separator: "/")
    }
}

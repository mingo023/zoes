/// One row of the agents sheet's tree: which sub-agent, how deep, and which connector lines run past it.
struct AgentTree: Equatable {
    /// The sub-agent's index in the spawn map.
    let index: Int
    /// 1 for an agent the main agent spawned.
    let depth: Int
    /// No sibling follows it, so its elbow ends here.
    let last: Bool
    /// For each level above its own, whether a later sibling there keeps that level's line going past it.
    let through: [Bool]

    /// The map's sub-agents in tree order, each under its spawner, from each agent's `parent`.
    static func rows(_ parents: [Int?]) -> [AgentTree] {
        var children: [Int?: [Int]] = [:]
        for (i, p) in parents.enumerated() { children[p.flatMap { parents.indices.contains($0) ? $0 : nil }, default: []].append(i) }
        var rows: [AgentTree] = []
        func walk(_ parent: Int?, _ through: [Bool]) {
            let kids = children[parent] ?? []
            for (k, i) in kids.enumerated() {
                let last = k == kids.count - 1
                rows.append(AgentTree(index: i, depth: through.count + 1, last: last, through: through))
                walk(i, through + [!last])
            }
        }
        walk(nil, [])
        return rows
    }
}

public struct MachinePolicy: Codable, Hashable, Sendable {
    public var machineId: String
    public var agentsFromOthers: String
    public var highestAccess: String
}

public struct MachinePolicyList: Codable, Hashable, Sendable {
    public var policies: [MachinePolicy]
}

public struct MachineRequest: Codable, Hashable, Sendable {
    public var machineId: String
    public var machineName: String
    public var action: String
    public var title: String
    public var projectId: String
    public var projectName: String
    public var access: String
    public var worktree: Bool
}

public struct MachinePolicySet: Codable, Hashable, Sendable {
    public var policy: MachinePolicy
}

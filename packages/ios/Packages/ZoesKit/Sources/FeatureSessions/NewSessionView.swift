import AttachUI
import DesignSystem
import Domain
import Stores
import SwiftUI
import Wire

enum StartProject: Hashable {
    case first
    case none
    case path(String)

    @MainActor
    func path(in workspace: WorkspaceStore) -> String {
        switch self {
        case .first: workspace.ownProjects.first?.path ?? ""
        case .none: ""
        case .path(let path): path
        }
    }
}

extension EnvironmentValues {
    /// The machines a new session can start on, which the app shell sets.
    @Entry public var launchHosts: [HostModel] = []
}

@MainActor
struct NewSessionView: View {
    @State private(set) var host: HostModel
    let preview: NewSessionPreview
    @State var confirmingFull = false
    /// The machine's agents came since it was picked, and the draft was checked against them.
    @State private var checked = false
    @State var accessPicked = false
    @State var confirmingStart = false
    @State var draft: NewSessionDraft
    @State var images: LaunchImages
    @State var requestId: String?
    @State var worktreeOptions = false
    @State var providersError: String?
    @State var open: NewSessionOpen?
    @State var attachSource: AttachSource?
    @State private var composerTop: CGFloat?
    /// The project picked before the machine changed, until the new one lists its own.
    @State private var wantedProject: String?
    @FocusState var focused: Bool
    @Environment(\.dismiss) private var dismiss
    @Environment(\.projectFace) var face
    @Environment(\.launchHosts) private var launchHosts
    @Environment(\.colorScheme) private var scheme
    @Environment(\.accessibilityReduceMotion) private var reduceMotion

    init(
        host: HostModel, project: StartProject, place: NewSessionDraft.Place?, prompt: String = "", images: LaunchImages? = nil,
        preview: NewSessionPreview = NewSessionPreview()
    ) {
        _host = State(initialValue: host)
        self.preview = preview
        var draft = NewSessionDraft(project: project.path(in: host.workspace), place: place ?? .newWorktree)
        draft.seed = Int.random(in: 0..<1_000_000)
        draft.prompt = prompt
        if let provider = preview.provider { draft.provider = provider }
        (draft.model, draft.effort) = (preview.model, preview.effort)
        _draft = State(initialValue: draft)
        _images = State(initialValue: images ?? LaunchImages(files: host.files, macName: host.name))
        _open = State(initialValue: preview.open)
    }

    var workspace: WorkspaceStore { host.workspace }
    var project: Project? { workspace.project(draft.project) }
    var mainTree: String { Self.main(of: project) ?? draft.project }
    var providers: AgentProviders? { workspace.providers }
    var info: ProviderInfo? { providers?.info(draft.provider.rawValue) }
    var neverAsks: Bool { info?.neverAsks == true }
    var branches: BranchList? { preview.branches ?? workspace.branches[mainTree] }
    var taken: Set<String> { Places.taken(project: project, branches: branches) }
    var canSpawn: Bool { host.hello?.scopes?.contains(.spawn) ?? true }
    var problem: String? {
        canSpawn ? draft.problem(taken: taken) : "Your machine doesn't let this phone start sessions"
    }
    var places: [Places.Option] { Places.options(canManage: workspace.canManage, canSpawn: canSpawn) }
    var existing: Places.Option? {
        project.flatMap { Places.existing(draft.place, project: $0, locals: workspace.locals, names: workspace.names) }
    }
    var online: Bool { host.link == .online }
    var accounts: [Account] {
        (preview.accounts ?? workspace.accounts[draft.provider.rawValue] ?? []).filter(\.signedIn)
    }

    var body: some View {
        Group {
            if let requestId {
                LaunchProgress(host: host, mac: host.mac, requestId: requestId)
            } else {
                compose
            }
        }
        .hidesNavigationBar()
        .sheet(isPresented: $worktreeOptions) {
            NavigationStack {
                WorktreeSheet(
                    project: project?.name, draft: $draft, branches: branches, branchError: workspace.branchErrors[mainTree],
                    retryBranches: { Task { await loadBranches() } }, canChooseSource: workspace.canManage, taken: taken,
                    setup: nil, actionTitle: "Done", cancel: { worktreeOptions = false }, action: { worktreeOptions = false })
            }
            .presentationDetents([.height(470), .large])
        }
        .task(id: host.id) { await load() }
        .onChange(of: workspace.ownProjects.map(\.path)) { _, paths in
            guard let wantedProject, !paths.isEmpty else { return }
            draft.move(from: wantedProject, to: workspace.ownProjects)
            self.wantedProject = nil
        }
        .onChange(of: places) { _, _ in settlePlace() }
        .onChange(of: online) { _, online in
            if online && !checked {
                Task { await load() }
            } else if online && workspace.branchErrors[mainTree] != nil {
                Task { await loadBranches() }
            }
        }
        .onChange(of: draft.provider) { _, provider in Task { [workspace] in try? await workspace.loadAccounts(provider: provider.rawValue) } }
        .onChange(of: draft.project) { _, _ in Task { await loadBranches() } }
        .animation(reduceMotion ? nil : .spring(duration: 0.28, bounce: 0.12), value: open)
    }

    // MARK: Compose

    nonisolated static let screenSpace = "screen"

    private var compose: some View {
        VStack(spacing: 0) {
            HStack {
                CircleButton(.close, label: "Close", large: true) { dismiss() }
                Spacer()
            }
            .padding(.horizontal, Space.l)
            .frame(height: 64)
            GeometryReader { room in
                ScrollView {
                    VStack(spacing: Space.xl) {
                        VStack(spacing: Space.m) {
                            Mascot(size: 76)
                            Text("New session").font(.system(size: 26, weight: .bold)).foregroundStyle(Palette.text.color).accessibilityAddTraits(.isHeader)
                        }
                        setup
                    }
                    .padding(.horizontal, Space.xl)
                    .padding(.vertical, Space.s)
                    .frame(maxWidth: 420)
                    .frame(maxWidth: .infinity, minHeight: room.size.height)
                }
                .scrollBounceBehavior(.basedOnSize)
                .scrollDismissesKeyboard(.interactively)
            }
            .overlay { if open == .attach || open == .access { Color.clear.contentShape(Rectangle()).onTapGesture { open = nil } } }
            VStack(spacing: Space.m) {
                note
                composer
                    .onGeometryChange(for: CGFloat.self) { $0.frame(in: .named(Self.screenSpace)).minY } action: { composerTop = $0 }
                    .overlay(alignment: .topLeading) {
                        composerMenu.environment(\.popoverRoom, composerTop.map { $0 - 2 * Space.s }).anchoredAbove(gap: Space.s)
                    }
            }
            .padding(.horizontal, Space.l)
            .padding(.bottom, Space.s)
            .frame(maxWidth: 744)
        }
        .coordinateSpace(.named(Self.screenSpace))
        .ditherBackground(Dither.newSession(draft.provider.rawValue, dark: scheme == .dark), height: 470)
        .background {
            Color.clear.overlay(alignment: .bottom) {
                DitherBackground(Dither.composerGlow(draft.provider.rawValue, dark: scheme == .dark)).frame(height: 300)
            }
            .ignoresSafeArea()
        }
        .screenBackground()
    }

    var hosts: [HostModel] { launchHosts.isEmpty ? [host] : launchHosts }

    func pick(host new: HostModel) {
        guard new.id != host.id else { return }
        let name = project?.name
        images = images.moved(to: new.files, macName: new.name)
        host = new
        providersError = nil
        draft.move(from: name, to: new.workspace.ownProjects)
        wantedProject = draft.project.isEmpty ? name ?? "" : nil
        settlePlace()
        (checked, accessPicked) = (false, false)
        draft.access = NewSessionDraft.defaultAccess()
        if let providers { check(providers) }
    }

    /// Drops what this machine's agents don't offer.
    private func check(_ providers: AgentProviders) {
        if !accessPicked { draft.access = NewSessionDraft.defaultAccess(mac: providers.defaultAccess) }
        if !providers.providers.contains(where: { $0.id == draft.provider.rawValue && $0.available }),
           let first = providers.providers.first(where: \.available) {
            draft.pick(provider: ProviderId(rawValue: first.id))
        }
        draft.keepSupported(providers.info(draft.provider.rawValue))
    }

    /// Off a place this machine doesn't offer.
    private func settlePlace() {
        guard existing == nil, !places.contains(where: { $0.place == draft.place }), let first = places.first else { return }
        draft.place = first.place
    }

    @ViewBuilder
    private var note: some View {
        // On a card, as Home's banners are: bare text over the dither is unreadable in dark.
        if let wait = Self.waiting(online: online, providers: providers != nil, failed: providersError != nil, mac: host.name) {
            Banner(wait, leading: .working)
        } else if let providersError {
            Banner(providersError, leading: .icon(.offline), actionTitle: "Try Again") { Task { await load() } }
        } else if let problem = problem ?? images.notice {
            Text(problem).font(Typography.footnote).foregroundStyle(Palette.red.color)
                .padding(.vertical, Space.s)
                .frame(maxWidth: .infinity, minHeight: 40, alignment: .leading)
                .padding(.horizontal, Space.m)
                .cardBackground()
        }
    }


    func toggle(_ menu: NewSessionOpen) {
        focused = false
        open = open == menu ? nil : menu
    }

    func attach(_ data: Data, _ name: String, _ thumbnail: Data?) {
        images.attach(data, name: name, thumbnail: thumbnail)
    }

    func pickAccess(_ value: String) {
        open = nil
        if AccessPill.confirms(value, from: draft.access.rawValue) {
            Haptics.warning()
            confirmingFull = true
        } else {
            draft.access = Access(rawValue: value)
            accessPicked = true
        }
    }

    func startTapped() {
        if draft.confirmsStart(neverAsks: neverAsks) {
            Haptics.warning()
            confirmingStart = true
        } else {
            start()
        }
    }

    var startBlocked: Bool { requestId != nil || !online || providers == nil || problem != nil || images.blocksStart }

    private func load() async {
        let host = host, workspace = host.workspace
        providersError = nil
        do {
            let providers = try await workspace.loadProviders()
            guard host === self.host else { return }
            check(providers)
            checked = true
        } catch {
            guard host === self.host else { return }
            // Offline says so on its own line, and loads again once the Mac is back.
            if online && providers == nil { providersError = ErrorText.describe(error, mac: host.name) }
        }
        _ = try? await workspace.loadAccounts(provider: draft.provider.rawValue)
        if host === self.host { await loadBranches() }
    }

    func loadBranches() async {
        guard workspace.canManage, !draft.project.isEmpty else { return }
        _ = try? await workspace.loadBranches(tree: mainTree)
    }

    func start() {
        let id = WorkspaceStore.newRequestId()
        let plan = draft.plan(
            taken: taken, localId: Sidebar.newLocalId(), localName: workspace.nextLocalName(project: draft.project), neverAsks: neverAsks,
            images: images.list.paths)
        workspace.add(plan, requestId: id, title: Self.title(draft.prompt), place: Self.key(plan.spec.checkout, makesWorktree: plan.worktree != nil))
        requestId = id
        workspace.runKept(id)
    }

    static func main(of project: Project?) -> String? {
        project.map { $0.worktrees.first(where: \.isMain)?.path ?? $0.path }
    }

    /// Why Start waits, when it waits on the Mac rather than on the draft.
    nonisolated static func waiting(online: Bool, providers: Bool, failed: Bool, mac: String) -> String? {
        if !online { return "\(mac) isn't connected. Start turns on when it's back." }
        if !providers && !failed { return "Loading agents from \(mac)…" }
        return nil
    }

    /// A start's row title: the prompt's first line.
    nonisolated static func title(_ prompt: String) -> String {
        prompt.split(whereSeparator: \.isNewline).first.map { $0.trimmingCharacters(in: .whitespaces) } ?? ""
    }

    /// The worktree or Local a plan starts in when it isn't a new worktree, as `.worktree` and `.local` routes key them.
    /// `makesWorktree`: a `worktree.create` runs first, and the checkout is only a stand-in until it has.
    nonisolated static func key(_ checkout: Checkout, makesWorktree: Bool) -> String? {
        switch checkout {
        case .worktree(let path, _): makesWorktree ? nil : path
        case .local(let id): id
        case .new: nil
        }
    }
}

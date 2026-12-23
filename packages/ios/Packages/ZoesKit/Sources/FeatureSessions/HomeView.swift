import DesignSystem
import Domain
import Stores
import SwiftUI
import Wire

/// What a sheet over the session lists makes, or the steps of a session being started.
enum Making: Identifiable, Hashable {
    case session(project: StartProject, place: NewSessionDraft.Place?, prompt: String = "")
    case worktree(project: String)
    case progress(requestId: String)

    var id: Self { self }
}

enum Scope: Hashable {
    case all
    case threads
    case project(String)
}

/// `only` fixes it to one project, without the title or filter; without `projects` the filter leaves projects out. Both serve a column beside a sidebar.
@MainActor
struct HomeView: View {
    let host: HostModel
    let mac: String
    var only: String?
    /// Pushes a route from where a link can't, as a menu.
    var open: ((Route) -> Void)?
    var projects = true
    var swiped: Set<String> = []
    @State private var scope: Scope
    @State private var query: String
    @AppStorage("sessions.sort") private var sort = Sidebar.SessionSort.newest
    @AppStorage("sessions.projectSort") private var projectSort = HomeList.ProjectSort.manual
    @State private var action: RowAction?
    @State private var making: Making?
    @State private var toast: Toast?
    /// The list shows, connected or not: it was live here, or the user asked for what was saved.
    @State private var showsSaved: Bool
    @Environment(\.colorScheme) private var colorScheme

    init(host: HostModel, mac: String, only: String? = nil, open: ((Route) -> Void)? = nil, projects: Bool = true, scope: Scope = .all,
         swiped: Set<String> = [], query: String = "", showsSaved: Bool = false) {
        self.host = host
        self.mac = mac
        self.only = only
        self.open = open
        self.projects = projects
        self.swiped = swiped
        _scope = State(initialValue: scope)
        _query = State(initialValue: query)
        _showsSaved = State(initialValue: showsSaved)
    }

    var body: some View {
        let built = host.homeList(sort: sort, projectSort: projectSort)
        VStack(spacing: 0) {
            if only == nil { topBar }
            if showsNoConnection {
                FirstLoad(host: host, showSaved: hasSaved ? { showsSaved = true } : nil)
            } else {
                list(built)
            }
        }
        .ditherBackground(.home(dark: colorScheme == .dark), height: 420)
        .screenBackground()
        .onChange(of: host.link, initial: true) { _, link in
            if link == .online { showsSaved = true }
        }
        #if os(iOS)
            .toolbar(only == nil ? .hidden : .automatic, for: .navigationBar)
        #endif
        .navigationTitle(only.flatMap { host.workspace.project($0)?.name } ?? host.name)
        .stale(host)
        .toast($toast)
        .sheet(item: $making) { making in MakingSheet(host: host, mac: mac, making: making) }
        .rowActions(host, $action)
    }

    private func list(_ built: HomeList.Built) -> some View {
        ScrollView {
            VStack(alignment: .leading, spacing: 0) {
                if only == nil { title(built).padding(.top, Space.s) }
                // Elsewhere (a pushed project, the iPad's column) the shell draws it above the screen.
                if only == nil && projects { ConnectionBanner(host: host).padding(.top, Space.m) }
                content(built).padding(.top, Space.l)
            }
            .padding(.horizontal, Space.l)
            .padding(.bottom, Space.xl)
            // A link outside a List otherwise takes the bordered style.
            .buttonStyle(.plain)
        }
        .scrollDismissesKeyboard(.immediately)
        .refreshable {
            var failed: (any Error)?
            async let sessions: Void = host.sessions.refresh()
            async let projects: Void = host.workspace.refreshProjects()
            do { try await sessions } catch { failed = error }
            do { try await projects } catch { failed = failed ?? error }
            if let note = Self.refreshNote(failed, mac: host.name, online: host.link == .online) { toast = Toast(note) }
        }
        .safeAreaInset(edge: .bottom, spacing: 0) { dock }
    }

    private var topBar: some View {
        HStack(spacing: Space.s) {
            HomeHeader(host: host)
            Spacer(minLength: Space.s)
            // The iPad's sidebar holds Settings.
            if projects, let open { CircleButton(.gear, label: "Settings", large: true) { open(.settings) } }
        }
        .padding(.horizontal, Space.l)
        .frame(minHeight: 56)
    }

    private func title(_ built: HomeList.Built) -> some View {
        HStack(alignment: .firstTextBaseline, spacing: Space.s) {
            Text("Sessions").textStyle(.largeTitle).foregroundStyle(Palette.text.color)
            Spacer(minLength: 0)
            Menu {
                Section("Show") { ChoiceButtons(scopeChoices(built)) }
                if case .project(let path) = scope, let section = built.sections.first(where: { $0.id == path }) {
                    Section(section.name) { ChoiceButtons(projectChoices(section, newSession: true)) }
                }
                Menu("Sort worktree sessions") { ChoiceButtons(sortChoices) }
                if !automationChoices.isEmpty { Section { ChoiceButtons(automationChoices) } }
            } label: {
                HStack(spacing: 5) {
                    Text(scopeName(built)).font(.system(size: 15, weight: .medium)).lineLimit(1)
                    Image(systemName: "chevron.down").font(.system(size: 10, weight: .semibold))
                }
                .foregroundStyle(Palette.text2.color)
                .hitTarget()
            }
            .buttonStyle(.plain)
            .menuIndicator(.hidden)
            .accessibilityLabel("Filter: \(scopeName(built))")
        }
    }

    private var dock: some View {
        HStack(spacing: 10) {
            SearchField("Search sessions", text: $query, floating: true)
            TimelineView(.explicit(host.reachabilityMarks)) { _ in
                let offline = !Self.canStart(host.reachability(at: .now))
                Button {
                    Haptics.tap()
                    making = .session(project: scopeProject, place: nil)
                } label: {
                    Icon.newSession.image(size: 21).font(.system(size: 19, weight: .medium)).foregroundStyle(Palette.textInverse.color)
                        .frame(width: 50, height: 50)
                        .background(Palette.text.color, in: Circle())
                        .floatingShadow()
                }
                .buttonStyle(.pressable)
                .disabled(offline)
                .opacity(offline ? 0.35 : 1)
                .accessibilityLabel("New session")
            }
        }
        .padding(.horizontal, Space.l)
        .padding(.top, Space.m)
        .padding(.bottom, Space.s)
        .background {
            LinearGradient(colors: [Palette.bg.color.opacity(0), Palette.bg.color], startPoint: .top, endPoint: .bottom).ignoresSafeArea().allowsHitTesting(false)
        }
    }

    @ViewBuilder
    private func content(_ built: HomeList.Built) -> some View {
        let places = SessionPlaces(built)
        let groups = groups(built, places)
        let searching = !query.trimmingCharacters(in: .whitespaces).isEmpty
        VStack(alignment: .leading, spacing: Space.xl) {
            UpNextSections(host: host, mac: mac, groups: groups, places: places, action: $action, swiped: swiped).id(shown)
            if groups.isEmpty { empty(searching: searching) }
            if !searching, case .project(let path) = shown, let section = built.sections.first(where: { $0.id == path }) {
                ProjectScope(host: host, mac: mac, section: section, menu: projectChoices(section, newSession: false), making: $making, action: $action,
                             swiped: swiped)
            }
        }
    }

    @ViewBuilder
    private func empty(searching: Bool) -> some View {
        Group {
            if searching {
                EmptyState("No matching sessions", figure: { Icon.search.image(size: 26).font(.system(size: 24)).foregroundStyle(Palette.text3.color) },
                           detail: "Try a title, project, branch or agent.")
            } else if projects && host.workspace.loaded && host.workspace.projects.isEmpty {
                EmptyState("No projects yet", mood: .waiting, detail: "Add a project on your machine to start sessions here.")
            } else {
                EmptyState("No sessions yet", mood: .waiting, detail: "Start one with the button below.")
            }
        }
        .padding(.vertical, Space.xxl)
    }

    private func groups(_ built: HomeList.Built, _ places: SessionPlaces) -> SessionGroups {
        let listed = host.sessions.recent.compactMap { host.sessions.session($0)?.listing.card }
        var ids: Set<String>
        switch shown {
        case .all: ids = Set(host.sessions.recent)
        case .threads: ids = places.threads
        case .project(let path): ids = Set(built.sections.first { $0.id == path }?.trees.flatMap(\.sessions) ?? [])
        }
        if !query.isEmpty {
            ids = ids.filter { id in
                guard let s = host.sessions.session(id)?.summary else { return false }
                let place = places.places[id]
                return Workspaces.matches(query, in: [SessionText.title(s), place?.project, place?.tree, AgentName.full(s.provider)].compactMap(\.self))
            }
        }
        return SessionGroups(upNext: host.sessions.upNext, cards: listed, ids: ids)
    }

    /// Whether anything the Mac sent can still be read.
    private var hasSaved: Bool { host.workspace.loaded || !host.sessions.sessions.isEmpty }

    private var showsNoConnection: Bool {
        only == nil && host.link != .online && !(hasSaved && showsSaved)
    }

    nonisolated static func canStart(_ reachability: Reachability) -> Bool {
        reachability == .online || reachability == .connecting
    }

    /// A new route can change `only` under the same view.
    private var shown: Scope {
        only.map(Scope.project) ?? scope
    }

    private func scopeName(_ built: HomeList.Built) -> String {
        switch scope {
        case .all: "All projects"
        case .threads: "Threads"
        case .project(let path): built.sections.first { $0.id == path }?.name ?? "All projects"
        }
    }

    private func scopeChoices(_ built: HomeList.Built) -> [Choice] {
        [Choice(title: "All projects", checked: scope == .all) { scope = .all }]
            + (projects ? built.sections : []).map { section in
                Choice(title: section.name, checked: scope == .project(section.id)) { scope = .project(section.id) }
            }
            + [Choice(title: "Threads", checked: scope == .threads) { scope = .threads }]
    }

    private var scopeProject: StartProject {
        if case .project(let path) = shown { return .path(path) }
        return .first
    }

    var sortChoices: [Choice] {
        [("Newest", Sidebar.SessionSort.newest), ("Status", .status), ("Recent activity", .activity), ("Name", .name)].map { title, value in
            Choice(title: title, checked: sort == value) { sort = value }
        }
    }

    var automationChoices: [Choice] {
        // A link inside a Menu doesn't push onto the stack.
        guard only == nil, let open, host.workspace.automations != nil else { return [] }
        return [Choice(title: "Automations", icon: .automation) { open(.automations(mac: mac)) }]
    }

    func projectChoices(_ section: HomeList.Section, newSession: Bool) -> [Choice] {
        var choices: [Choice] = []
        if newSession { choices.append(Choice(title: "New Session", icon: .newSession) { making = .session(project: .path(section.id), place: nil) }) }
        if host.workspace.canManage {
            choices.append(Choice(title: "New Worktree", icon: .worktree) { making = .worktree(project: section.id) })
            choices.append(Choice(title: "New Local", icon: .laptop) { action = .newLocal(project: section.id) })
        }
        if let open, host.hello?.has(Caps.gh) == true {
            choices.append(Choice(title: "Pull Requests", icon: .prOpen) { open(.pullRequests(mac: mac, project: section.id)) })
        }
        return choices
    }

    /// Nothing while offline, which the stale strip already says, or when cancelled.
    nonisolated static func refreshNote(_ error: (any Error)?, mac: String, online: Bool) -> String? {
        guard let error, online, let why = ErrorText.describe(error, mac: mac) else { return nil }
        return "Couldn't refresh · \(why)"
    }
}

enum TreeRow {
    static func route(_ tree: HomeList.Tree, mac: String) -> Route {
        tree.kind == .local ? .local(mac: mac, id: tree.id) : .worktree(mac: mac, path: tree.id)
    }

    static func symbol(_ kind: HomeList.Tree.Kind) -> String {
        switch kind {
        case .own: Icon.laptop.systemName
        case .local: Icon.laptop.systemName
        case .worktree: Icon.worktree.systemName
        }
    }
}

/// A new session or worktree, or a session's steps, over the list it was asked from.
@MainActor
struct MakingSheet: View {
    let host: HostModel
    let mac: String
    let making: Making

    var body: some View {
        NavigationStack {
            switch making {
            case .session(let project, let place, let prompt):
                NewSessionView(host: host, project: project, place: place, prompt: prompt)
            case .worktree(let project):
                NewWorktreeView(host: host, project: project)
            case .progress(let requestId):
                LaunchProgress(host: host, mac: mac, requestId: requestId)
            }
        }
    }
}

extension HostModel {
    /// The chats of the worktree or Local `route` names, in its list's order; of a project, those of its main checkout.
    public func chats(in route: Route) -> [Route] {
        let trees = homeList().sections.flatMap { section in section.trees.map { (section, $0) } }
        let found = trees.first { section, tree in
            if case .project(_, let path) = route { return section.id == path && tree.kind == .own }
            return TreeRow.route(tree, mac: mac) == route
        }
        return found?.1.sessions.map { .chat(mac: mac, agentId: $0) } ?? []
    }

    /// The home list from what the stores hold now, without the trees being deleted.
    func homeList(sort: Sidebar.SessionSort = .newest, projectSort: HomeList.ProjectSort = .manual, open: String? = nil)
        -> HomeList.Built
    {
        let w = workspace
        let listed = sessions.recent.compactMap { sessions.session($0)?.listing }
        return HomeList.build(projects: w.projects, names: w.names, locals: w.locals, localOfTerminal: w.localOfTerminal, sessions: listed,
                              terminalCwds: w.terminalCwds, open: open, sort: sort, projectSort: projectSort, hiding: w.hidden)
    }
}

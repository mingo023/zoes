import DesignSystem
import Domain
import Stores
import SwiftUI
import Wire

/// What a sheet over the session lists makes, or the steps of a session being started.
enum Making: Identifiable, Hashable {
    case session(project: String?, place: NewSessionDraft.Place?, prompt: String = "")
    case worktree(project: String)
    case progress(requestId: String)

    var id: Self { self }
}

/// One Mac's Home: its name and link, search, the scope strip, then what the picked scope holds: Up next, Working and
/// Recent for All; a project's worktrees and Locals; or the threads. While searching, matching sessions from every scope
/// show instead. `only` fixes it to one project, without the title or strip, for a column beside a sidebar; without
/// `projects` the strip leaves the projects out, for a column beside a sidebar that holds them.
@MainActor
struct HomeView: View {
    let host: HostModel
    let mac: String
    var only: String?
    /// Pushes a route from where a link can't, as a menu.
    var open: ((Route) -> Void)?
    var projects = true
    /// Rows slid open by session id, for the gallery.
    var swiped: [String: HorizontalEdge] = [:]
    @State private var scope: Scope
    @State private var query = ""
    @AppStorage("sessions.sort") private var sort = Sidebar.SessionSort.newest
    @AppStorage("sessions.projectSort") private var projectSort = HomeList.ProjectSort.manual
    @State private var action: RowAction?
    @State private var making: Making?
    @State private var toast: Toast?
    @Environment(\.colorScheme) private var colorScheme

    init(host: HostModel, mac: String, only: String? = nil, open: ((Route) -> Void)? = nil, projects: Bool = true, scope: Scope = .all,
         swiped: [String: HorizontalEdge] = [:]) {
        self.host = host
        self.mac = mac
        self.only = only
        self.open = open
        self.projects = projects
        self.swiped = swiped
        _scope = State(initialValue: scope)
    }

    var body: some View {
        let built = host.homeList(query: query, sort: sort, projectSort: projectSort)
        let searching = !query.trimmingCharacters(in: .whitespaces).isEmpty
        ScrollView {
            VStack(alignment: .leading, spacing: 0) {
                topBar
                if only == nil { HomeHeader(host: host).padding(.horizontal, Space.l).padding(.top, Space.xs) }
                // Elsewhere (a pushed project, the iPad's column) the shell draws it above the screen.
                if only == nil && projects { ConnectionBanner(host: host).padding(.horizontal, Space.l).padding(.top, Space.m) }
                SearchField("Search sessions, branches", text: $query).padding(.horizontal, Space.l).padding(.top, Space.m).padding(.bottom, Space.l)
                if only == nil {
                    ScopeStrip(projects: projects ? built.sections : [], scope: $scope) { ChoiceButtons(projectChoices($0, newSession: true)) }
                        .padding(.bottom, Space.section)
                }
                VStack(alignment: .leading, spacing: 0) {
                    if searching {
                        results(built)
                    } else {
                        content(built)
                    }
                }
                .padding(.horizontal, Space.l)
                .padding(.bottom, Space.xl)
            }
            // A link outside a List otherwise takes the bordered style.
            .buttonStyle(.plain)
        }
        .scrollDismissesKeyboard(.immediately)
        .ditherBackground(.home(dark: colorScheme == .dark), height: 420)
        .screenBackground()
        .overlay { firstLoad }
        #if os(iOS)
            .toolbar(only == nil ? .hidden : .automatic, for: .navigationBar)
        #endif
        .navigationTitle(only.flatMap { host.workspace.project($0)?.name } ?? host.name)
        .refreshable {
            var failed: (any Error)?
            do { try await host.sessions.refresh() } catch { failed = error }
            do { try await host.workspace.refreshProjects() } catch { failed = failed ?? error }
            if let note = Self.refreshNote(failed, mac: host.name, online: host.link == .online) { toast = Toast(note) }
        }
        .stale(host)
        .toast($toast)
        .sheet(item: $making) { making in MakingSheet(host: host, mac: mac, making: making) }
        .rowActions(host, $action)
    }

    /// ⋯ and New Session at the top's trailing end, over the dither.
    private var topBar: some View {
        HStack(spacing: Space.s) {
            Spacer()
            ChoiceMenu(icon: .more, label: "Options") {
                Section("Sessions") { ChoiceButtons(sortChoices) }
                ChoiceButtons(automationChoices)
            }
            CircleButton(.plus, label: "New Session") { making = .session(project: scopeProject, place: nil) }
        }
        .padding(.horizontal, Space.l)
        .frame(height: 52)
    }

    @ViewBuilder
    private func content(_ built: HomeList.Built) -> some View {
        switch shown {
        case .project(let path):
            if let section = built.sections.first(where: { $0.id == path }) {
                ProjectScope(host: host, mac: mac, section: section, menu: projectChoices(section, newSession: false), making: $making, action: $action,
                             swiped: swiped)
            } else {
                all(built)
            }
        case .threads:
            ThreadsScope(host: host, mac: mac, ids: built.elsewhere, making: $making, action: $action, swiped: swiped)
        case .all:
            all(built)
        }
    }

    @ViewBuilder
    private func all(_ built: HomeList.Built) -> some View {
        UpNextSections(host: host, mac: mac, places: SessionPlaces(built), action: $action, swiped: swiped)
        if projects && host.workspace.loaded && host.workspace.projects.isEmpty {
            EmptyState("No projects yet", mood: .waiting, detail: "Add a project on your Mac to start sessions here.")
                .padding(.vertical, Space.xl)
                .cardBackground()
                .padding(.top, Space.xl)
        }
    }

    /// Sessions matching the search from every scope: those in projects, then threads.
    @ViewBuilder
    private func results(_ built: HomeList.Built) -> some View {
        let ids = built.matches.map(\.id) + built.elsewhere
        if ids.isEmpty {
            ContentUnavailableView.search(text: query).padding(.top, Space.xl)
        } else {
            let places = SessionPlaces(host.homeList(sort: sort))
            VStack(alignment: .leading, spacing: 0) {
                SectionHeader("Sessions", count: "\(ids.count)")
                SessionCard(host: host, mac: mac, ids: ids, action: $action) { places.meta($0.id, pinned: $0.summary.pinned == true) }
            }
        }
    }

    @ViewBuilder
    private var firstLoad: some View {
        if !host.workspace.loaded && host.workspace.projects.isEmpty { FirstLoad(host: host) }
    }

    /// The scope on screen: `only`'s project, which a new route can change under the same view, else the one picked.
    private var shown: Scope {
        only.map(Scope.project) ?? scope
    }

    /// The project a new session starts in: the one picked, else none.
    private var scopeProject: String? {
        if case .project(let path) = shown { return path }
        return nil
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

    /// What can be made in a project: a session (from its tile), a worktree or Local when the Mac lets this phone, and its
    /// pull requests when the Mac reads GitHub.
    func projectChoices(_ section: HomeList.Section, newSession: Bool) -> [Choice] {
        var choices: [Choice] = []
        if newSession { choices.append(Choice(title: "New Session", icon: .newSession) { making = .session(project: section.id, place: nil) }) }
        if host.workspace.canManage {
            choices.append(Choice(title: "New Worktree", icon: .worktree) { making = .worktree(project: section.id) })
            choices.append(Choice(title: "New Local", icon: .laptop) { action = .newLocal(project: section.id) })
        }
        if let open, host.hello?.has(Caps.gh) == true {
            choices.append(Choice(title: "Pull Requests", icon: .prOpen) { open(.pullRequests(mac: mac, project: section.id)) })
        }
        return choices
    }

    /// What a pull to refresh that failed says; nothing while offline, which the stale strip already says, or when cancelled.
    nonisolated static func refreshNote(_ error: (any Error)?, mac: String, online: Bool) -> String? {
        guard let error, online, let why = ErrorText.describe(error, mac: mac) else { return nil }
        return "Couldn't refresh · \(why)"
    }
}

/// Where a worktree's or Local's row goes, and its icon.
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
                NewSessionView(host: host, mac: mac, project: project, place: place, prompt: prompt)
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
    func homeList(query: String = "", sort: Sidebar.SessionSort = .newest, projectSort: HomeList.ProjectSort = .manual, open: String? = nil)
        -> HomeList.Built
    {
        let w = workspace
        let listed = sessions.recent.compactMap { sessions.session($0)?.listing }
        return HomeList.build(projects: w.projects, names: w.names, locals: w.locals, localOfTerminal: w.localOfTerminal, sessions: listed,
                              terminalCwds: w.terminalCwds, open: open, query: query, sort: sort, projectSort: projectSort, hiding: w.hidden)
    }
}

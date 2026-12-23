import AttachUI
import DesignSystem
import Domain
import Stores
import SwiftUI
import Wire

extension NewSessionView {
    var composer: some View {
        ComposerBox(plusLabel: "Attachments and access", plusOpen: open == .attach || open == .access, plus: { toggle(open == .access ? .access : .attach) }) {
            if !images.list.isEmpty {
                AttachmentStrip(images: images.list, locked: false, detach: { images.detach($0) }, retry: { images.retry($0) })
                    .padding([.horizontal, .top], Space.m)
            }
        } editor: {
            let hint = "Message \(AgentName.label(draft.provider.rawValue))"
            TextField(hint, text: $draft.prompt, prompt: Text(hint).foregroundStyle(Palette.text3.color), axis: .vertical)
                .lineLimit(1...8)
                .textStyle(.body)
                .foregroundStyle(Palette.text.color)
                .textFieldStyle(.plain)
                .focused($focused)
                #if os(iOS)
                    .pastesImages(attach)
                #endif
        } trailing: {
            startButton
        }
        .attachPickers($attachSource, attach: attach, unreadable: { images.unreadable() })
        .confirmsFullAccess($confirmingFull, who: AgentName.label(draft.provider.rawValue)) {
            draft.access = .full
            accessPicked = true
        }
    }

    private var startButton: some View {
        Button(action: startTapped) {
            Image(systemName: "arrow.up")
                .font(.system(size: 15, weight: .bold))
                .foregroundStyle((startBlocked ? Palette.text3 : Palette.textInverse).color)
                .frame(width: 32, height: 32)
                .background((startBlocked ? Palette.fill : Palette.text).color, in: Circle())
                .hitTarget()
        }
        .buttonStyle(.pressable)
        .disabled(startBlocked)
        .accessibilityLabel("Start")
        .confirmsFullAccess($confirmingStart, who: AgentName.label(draft.provider.rawValue), action: "Start with Full") { start() }
    }

    // MARK: Setup

    var setup: some View {
        let shape = RoundedRectangle(cornerRadius: 22, style: .continuous)
        return VStack(spacing: Space.m) {
            VStack(spacing: 0) {
                machineRow
                line
                projectRow
                line
                agentRow
                if !ModelPicks.models(draft.provider).isEmpty {
                    line
                    modelRow
                }
                if info?.efforts.isEmpty == false {
                    line
                    effortRow
                }
            }
            .buttonStyle(.plain)
            .glass(in: shape)
            .overlay(shape.strokeBorder(Palette.line.color, lineWidth: Border.width))
            if project != nil {
                placeSegments
                if draft.place == .newWorktree { branchButton }
            }
        }
    }

    private var line: some View { Palette.line.color.frame(height: Border.width).padding(.leading, Space.l) }

    @ViewBuilder
    private var machineRow: some View {
        if hosts.count > 1 { machineMenu } else { machineLabel }
    }

    private var machineLabel: some View {
        SetupRow("Machine", value: host.name, picks: hosts.count > 1) { Icon.laptop.image(size: 17).font(.system(size: 14)) }
    }

    private var machineMenu: some View {
        Menu {
            ForEach(hosts, id: \.id) { other in
                Button { pick(host: other) } label: {
                    Text(other.name)
                    if other.link != .online { Text(other.reachability(at: .now).label) }
                    if other.id == host.id { Image(systemName: "checkmark") }
                }
            }
        } label: {
            machineLabel
        }
    }

    private var projectRow: some View {
        let own = workspace.ownProjects
        let picks = own.count > 1 || (project == nil && !own.isEmpty)
        return Menu {
            ForEach(own, id: \.path) { item in
                Button { draft.pick(project: item.path) } label: {
                    Text(item.name)
                    if item.path == draft.project { Image(systemName: "checkmark") }
                }
            }
        } label: {
            SetupRow("Project", value: project?.name ?? "No project", picks: picks) {
                if let project { ProjectIcon(face(project.name), size: 20) }
            }
        }
        .disabled(!picks)
    }

    private var agentRow: some View {
        Button { toggle(.agent) } label: {
            SetupRow("Agent", value: AgentPicker.name(draft.provider.rawValue)) { AgentTile(draft.provider.rawValue, size: 20) }
        }
        .sheet(isPresented: opened(.agent)) {
            agentMenu.presentationDetents([.medium, .large]).presentationDragIndicator(.visible)
        }
    }

    private var modelRow: some View {
        Button { toggle(.model) } label: { SetupRow("Model", value: draft.model.map(modelName) ?? "Default") { EmptyView() } }
            .popover(isPresented: opened(.model), arrowEdge: .top) {
                picker(levels: [], models: ModelPicks.models(draft.provider)).presentationCompactAdaptation(.popover)
            }
    }

    private var effortRow: some View {
        let efforts = info?.efforts ?? []
        return Button { toggle(.effort) } label: {
            SetupRow(AgentName.effort(draft.provider.rawValue), value: draft.effort.map(ModelPicks.levelName) ?? "Default") { EmptyView() }
        }
        .popover(isPresented: opened(.effort), arrowEdge: .top) {
            picker(levels: ModelPicks.levels(efforts), models: []).presentationCompactAdaptation(.popover)
        }
    }

    private func opened(_ menu: NewSessionOpen) -> Binding<Bool> {
        Binding(get: { open == menu }, set: { if !$0, open == menu { open = nil } })
    }

    @ViewBuilder
    private var placeSegments: some View {
        let options = (existing.map { [$0] } ?? []) + places
        if options.count > 1 {
            SegmentedControl(options.map { Segment("\($0.place)", title: $0.label) }, selected: "\((options.first { $0.place == draft.place } ?? options[0]).place)") { id in
                Haptics.tap()
                if let option = options.first(where: { "\($0.place)" == id }) { draft.place = option.place }
            }
        } else if let only = options.first {
            Label { Text(only.label) } icon: { only.symbol.image(size: 14) }.font(Typography.footnote).foregroundStyle(Palette.text2.color)
        }
    }

    private var branchButton: some View {
        Button { worktreeOptions = true } label: {
            HStack(spacing: 5) {
                branchIcon.image(size: 13).font(.system(size: 12))
                Text("From \(Text(branchLabel).font(.system(size: 13, weight: .medium, design: .monospaced)))").lineLimit(1).truncationMode(.middle)
                Image(systemName: "chevron.right").font(.system(size: 9, weight: .semibold)).foregroundStyle(Palette.text3.color)
            }
            .font(.system(size: 14))
            .foregroundStyle(Palette.text2.color)
            .hitTarget()
        }
        .buttonStyle(.pressable)
        .padding(.vertical, -6)
        .accessibilityLabel("Starts from \(branchLabel)")
    }

    private var branchIcon: Icon {
        if case .pr = draft.source { .prOpen } else { .branch }
    }

    private var branchLabel: String {
        switch draft.source {
        case .new: return draft.base ?? Places.defaultBase(project: project, branches: branches) ?? "the default branch"
        case .branch(let b): return b.isEmpty ? "a branch you pick" : b
        case .pr(let typed): return typed.isEmpty ? "a pull request you pick" : "PR \(typed)"
        }
    }

    // MARK: Menus

    @ViewBuilder
    var composerMenu: some View {
        Group {
            switch open {
            case .attach?: plusMenu
            case .access?: AccessMenu(choices: AccessPill.choices(launching: true), picked: draft.access.rawValue, pick: pickAccess).frame(width: 290)
            default: EmptyView()
            }
        }
        .transition(.scale(scale: 0.92, anchor: .bottomLeading).combined(with: .opacity))
    }

    private var plusMenu: some View {
        let images = AttachSource.available.map { source in
            CardChoice(id: source.id, title: source.title, leading: Self.glyph(source.icon)) {
                open = nil
                attachSource = source
            }
        }
        // An agent that never asks before a tool has only Full, so nothing to pick.
        let access = CardChoice(
            id: "access", title: "Access", hint: AccessPill.label(draft.access(neverAsks: neverAsks).rawValue), leading: Self.glyph(AccessMenu.icon(draft.access(neverAsks: neverAsks).rawValue))
        ) { open = neverAsks ? nil : .access }
        return CardChoiceMenu(groups: [images, [access]], width: 250)
    }

    private var agentMenu: some View {
        let available = providers?.providers.filter(\.available).map(\.id) ?? []
        let named = accounts.map { AgentPicker.Account(id: $0.id, name: SessionText.account($0)) }
        return AgentPicker(
            agents: available, provider: draft.provider.rawValue, supportsPlan: info?.plan == true, plan: $draft.plan, chat: $draft.chat,
            accounts: named.isEmpty ? [] : [.init(id: nil, name: "Default Account")] + named, account: draft.account,
            pick: { draft.pick(provider: ProviderId(rawValue: $0)) }, pickAccount: { draft.account = $0 })
    }

    private func picker(levels: [String], models: [ModelEffortPicker.Model]) -> some View {
        let efforts = info?.efforts ?? []
        let level = ModelPicks.level(of: draft.effort, in: efforts)
        return ModelEffortPicker(
            provider: draft.provider.rawValue, effortTitle: AgentName.effort(draft.provider.rawValue), levels: levels, level: level, unsetFirst: true,
            levelHint: ModelPicks.hint(level: level, efforts: efforts), models: models, model: draft.model ?? "",
            pickLevel: { draft.effort = ModelPicks.effort(at: $0, in: efforts) },
            pickModel: {
                draft.model = $0.isEmpty ? nil : $0
                open = nil
            }
        )
        .frame(width: 310)
    }

    private static func glyph(_ icon: Icon) -> AnyView {
        AnyView(icon.image(size: 18).font(.system(size: 16)).foregroundStyle(Palette.text2.color))
    }
}

extension Places.Option {
    var symbol: Icon {
        switch icon {
        case "worktree": .worktree
        case "laptop": .laptop
        default: .folder
        }
    }
}

extension View {
    /// Draws this view above the top edge of the view it is an overlay of, `gap` clear of it, whatever its height.
    func anchoredAbove(gap: CGFloat) -> some View {
        fixedSize(horizontal: false, vertical: true).frame(height: 0, alignment: .bottom).offset(y: -gap)
    }
}

@MainActor
private struct SetupRow<Leading: View>: View {
    let title: String
    let value: String
    let picks: Bool
    let leading: Leading
    @Environment(\.dynamicTypeSize) private var typeSize

    init(_ title: String, value: String, picks: Bool = true, @ViewBuilder leading: () -> Leading) {
        self.title = title
        self.value = value
        self.picks = picks
        self.leading = leading()
    }

    var body: some View {
        let stacks = typeSize.isAccessibilitySize
        let layout = stacks ? AnyLayout(VStackLayout(alignment: .leading, spacing: Space.xs)) : AnyLayout(HStackLayout(spacing: Space.s))
        layout {
            Text(title).foregroundStyle(Palette.text2.color)
            if !stacks { Spacer(minLength: Space.m) }
            HStack(spacing: Space.s) {
                leading.accessibilityHidden(true)
                Text(value).fontWeight(.medium).foregroundStyle(Palette.text.color).lineLimit(stacks ? 2 : 1).multilineTextAlignment(.leading)
                if stacks { Spacer(minLength: 0) }
                if picks { Image(systemName: "chevron.up.chevron.down").font(.system(size: 11, weight: .semibold)).foregroundStyle(Palette.text3.color) }
            }
        }
        .font(Typography.callout)
        .padding(.horizontal, Space.l)
        .padding(.vertical, stacks ? Space.s : 0)
        .frame(minHeight: 48)
        .contentShape(Rectangle())
        .accessibilityElement(children: .combine)
    }
}

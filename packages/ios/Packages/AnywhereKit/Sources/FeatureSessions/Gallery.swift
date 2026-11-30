import DesignSystem
import Domain
import Fixtures
import Stores
import SwiftUI
import Wire

/// Home, its scopes and the worktree page as page 04 draws them (2.1–2.15, 3.1–3.2), over `HomeSample`. The system's
/// chrome (status bar, tab bar, menus, action sheets) doesn't render on the Mac, so scenes draw it here around the real
/// screens; the rows of each menu come from the same `Choice`s the app's menus list.
public enum SessionsGallery {
    @MainActor public static var scenes: [GalleryScene] {
        [
            scene("d2.1", height: 1205) { home($0) },
            scene("d2.2", height: 1205, dark: true) { home($0) },
            scene("d2.3") { home($0, swiped: ["swiftdata": .leading, "calendar": .trailing]) },
            scene("d2.4") { host in
                home(host).overlay(alignment: .topLeading) {
                    MacSwitcherCard {
                        ForEach([("MacBook Pro", "2 up next · Connected", true), ("Mac mini", "0 up next · Connected", false), ("Studio", "1 up next · Asleep", false)],
                                id: \.0) { name, detail, current in
                            Button {} label: {
                                Label {
                                    Text(name)
                                    Text(detail).font(Typography.meta).foregroundStyle(Palette.text2.color)
                                } icon: {
                                    Image(systemName: current ? "checkmark" : Icon.laptop.systemName)
                                }
                            }
                        }
                        Button("Pair another Mac", systemImage: Icon.plus.systemName) {}
                        Button("Terminals", systemImage: Icon.terminal.systemName) {}
                    }
                    .padding(.top, 154).padding(.leading, Space.l)
                }
            },
            scene("d2.5") { host in
                let view = HomeView(host: host, mac: Sample.mac, open: { _ in })
                return home(host).overlay(alignment: .topTrailing) {
                    MenuCard([MenuSection("Sessions", leadingChecks: true, items: view.sortChoices.map(\.item)),
                              MenuSection(items: [Choice(title: "Automations", icon: .automation) {}.item])])
                        .padding(.top, 100).padding(.trailing, Space.l)
                }
            },
            scene("d2.6") { home($0).overlay { ActionSheet(title: "Close Calendar drag to reschedule?", message: "The agent and its terminal end.", action: "Close Session") } },
            scene("d2.7") { host in
                let view = HomeView(host: host, mac: Sample.mac, open: { _ in })
                let ferry = host.homeList().sections[0]
                return ZStack(alignment: .topLeading) {
                    home(host).blur(radius: 8).overlay(Color.black.opacity(0.06))
                    VStack(alignment: .leading, spacing: Space.s) {
                        ProjectTile(.pixel(PixelIcon.stable(for: "Ferry")), name: "Ferry").padding(.horizontal, 6).padding(.vertical, 8)
                            .background(Palette.surface.color, in: RoundedRectangle(cornerRadius: Radius.tile, style: .continuous))
                        MenuCard([MenuSection(items: view.projectChoices(ferry, newSession: true).map(\.item))], width: 220)
                    }
                    .padding(.top, 276).padding(.leading, 161)
                }
            },
            scene("d2.8", host: HomeSample.host(empty: true)) { home($0) },
            scene("d2.9", height: 1410) { _ in ScopeStripSheet() },
            scene("d2.10") { host in
                home(host, scope: .threads).overlay(alignment: .topTrailing) {
                    MenuCard([MenuSection(items: [Choice(title: "Rename", icon: .edit) {}.item, Choice(title: "Delete", icon: .trash, destructive: true) {}.item])],
                             width: 220)
                        .padding(.top, 500).padding(.trailing, Space.l)
                }
            },
            scene("d2.11") { host in
                home(host, scope: .threads).overlay {
                    ActionSheet(title: "Delete this thread?", message: "“Why does tailscale serve return 502?” and its folder, which holds 3 files, are deleted.",
                                action: "Delete Thread")
                }
            },
            scene("d2.12") { home($0, scope: .threads, swiped: ["sqlite": .trailing]) },
            scene("d2.13") { home($0, scope: .project(HomeSample.ferry)) },
            scene("d2.14") { home($0, scope: .threads) },
            scene("d2.15") { host in
                let view = HomeView(host: host, mac: Sample.mac, open: { _ in })
                let ferry = host.homeList().sections[0]
                return home(host, scope: .project(HomeSample.ferry)).overlay(alignment: .topTrailing) {
                    MenuCard([MenuSection(items: view.projectChoices(ferry, newSession: false).map(\.item))], width: 230)
                        .padding(.top, 424).padding(.trailing, Space.l)
                }
            },
            scene("d3.1") { tree($0, HomeSample.walletRetry) },
            scene("d3.2") { host in
                tree(host, HomeSample.applePay).overlay(alignment: .topTrailing) {
                    MenuCard([MenuSection(items: [Choice(title: "Rename", icon: .edit) {}.item, Choice(title: "Delete", icon: .trash, destructive: true) {}.item])],
                             width: 220)
                        .padding(.top, 100).padding(.trailing, 60)
                }
            },
        ].flatMap { $0 }
    }

    /// A scene in light, or only in dark where the design draws dark.
    @MainActor static func scene(_ name: String, height: CGFloat = 852, dark: Bool = false, host: @autoclosure @escaping @MainActor () -> HostModel = HomeSample.host(),
                                 _ screen: @escaping @MainActor (HostModel) -> some View) -> [GalleryScene] {
        [GalleryScene(name, size: CGSize(width: 393, height: height), dark: dark) {
            AnyView(screen(host()).preferredColorScheme(dark ? .dark : .light))
        }]
    }

    /// Home as the phone shows it: under the status bar, over the tab bar.
    @MainActor static func home(_ host: HostModel, scope: Scope = .all, swiped: [String: HorizontalEdge] = [:]) -> some View {
        phone(HomeView(host: host, mac: Sample.mac, open: { _ in }, scope: scope, swiped: swiped))
    }

    /// The worktree page with its bar drawn in: back, ⋯ and New Session.
    @MainActor static func tree(_ host: HostModel, _ key: String) -> some View {
        phone(TreeView(host: host, mac: Sample.mac, key: key, open: { _ in }, bar: { _, _ in
            AnyView(HStack(spacing: Space.s) {
                CircleButton(.chevronLeft, label: "Sessions") {}
                Spacer()
                CircleButton(.more, label: "More") {}
                CircleButton(.plus, label: "New Session") {}
            }
            .frame(height: 52))
        }))
    }

    @MainActor static func phone(_ screen: some View) -> some View {
        screen
            .scrollIndicators(.never)
            .safeAreaInset(edge: .top, spacing: 0) { Color.clear.frame(height: 54) }
            .safeAreaInset(edge: .bottom, spacing: 0) {
                TabBar([TabItem("Sessions", icon: .sessions, badge: 2), TabItem("Settings", icon: .gear)], selected: "Sessions") { _ in }
                    .padding(.bottom, 34)
            }
    }
}

/// The system action sheet as page 04 draws it, over a dimmed screen.
@MainActor
private struct ActionSheet: View {
    let title: String
    let message: String
    let action: String

    var body: some View {
        ZStack(alignment: .bottom) {
            Color.black.opacity(0.2).ignoresSafeArea()
            VStack(spacing: Space.s) {
                VStack(spacing: 0) {
                    VStack(spacing: Space.xs) {
                        Text(title).font(.system(size: 13, weight: .semibold))
                        Text(message).font(.system(size: 13))
                    }
                    .foregroundStyle(Palette.text2.color)
                    .multilineTextAlignment(.center)
                    .padding(.horizontal, Space.l)
                    .padding(.vertical, 14)
                    Palette.line.color.frame(height: Border.width)
                    Text(action).font(.system(size: 18)).foregroundStyle(Palette.red.color).frame(maxWidth: .infinity, minHeight: 56)
                }
                .background(Palette.sheet.color, in: RoundedRectangle(cornerRadius: 14, style: .continuous))
                Text("Cancel").font(.system(size: 18, weight: .semibold)).foregroundStyle(Palette.accent.color).frame(maxWidth: .infinity, minHeight: 56)
                    .background(Palette.sheet.color, in: RoundedRectangle(cornerRadius: 14, style: .continuous))
            }
            .padding(.horizontal, Space.s)
            .padding(.bottom, 34)
        }
    }
}

/// 2.9: the scope strip as Home shows it, in dark with a project picked, and its long-press menu.
@MainActor
private struct ScopeStripSheet: View {
    var body: some View {
        let host = HomeSample.host()
        let sections = host.homeList().sections
        let view = HomeView(host: host, mac: Sample.mac, open: { _ in })
        VStack(alignment: .leading, spacing: Space.m) {
            label("As on Home · All selected, scrolls sideways")
            ScopeStrip(projects: sections, scope: .constant(.all)) { _ in EmptyView() }
            label("Dark · Ferry selected")
            ScopeStrip(projects: sections, scope: .constant(.project(HomeSample.ferry))) { _ in EmptyView() }
                .padding(.vertical, Space.l)
                .background(Palette.bg.color, in: RoundedRectangle(cornerRadius: Radius.card, style: .continuous))
                .environment(\.colorScheme, .dark)
                .padding(.horizontal, Space.l)
            label("Long-press a project · the project menu")
            HStack(alignment: .top, spacing: Space.l) {
                ProjectTile(.pixel(PixelIcon.stable(for: "Ferry")), name: "Ferry")
                MenuCard([MenuSection(items: view.projectChoices(sections[0], newSession: true).map(\.item))], width: 230)
            }
            .padding(.horizontal, Space.l)
            label("The icon pack")
            LazyVGrid(columns: Array(repeating: GridItem(.flexible()), count: 4), spacing: Space.m) {
                ForEach(PixelIcon.allCases, id: \.self) { icon in
                    VStack(spacing: Space.xs) {
                        ProjectIcon(.pixel(icon), size: 40)
                        Text(icon.rawValue).textStyle(.meta).foregroundStyle(Palette.text2.color)
                    }
                }
            }
            .padding(Space.l)
            .cardBackground()
            .padding(.horizontal, Space.l)
            Spacer()
        }
        .padding(.top, Space.xl)
        .frame(maxWidth: .infinity, maxHeight: .infinity, alignment: .topLeading)
        .ditherBackground(.home(dark: false), height: 420)
        .screenBackground()
    }

    private func label(_ text: String) -> some View {
        Text(text).font(.system(size: 17, weight: .medium)).foregroundStyle(Palette.text.color).padding(.horizontal, Space.l).padding(.top, Space.s)
    }
}

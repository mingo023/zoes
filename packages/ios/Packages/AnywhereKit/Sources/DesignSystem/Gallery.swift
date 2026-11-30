import Domain
import SwiftUI

/// Scenes for the gallery: the shared pieces features build their screens from, each in light and dark, named `design-*`.
public enum DesignSystemGallery {
    static let mac = "MacBook Pro"

    @MainActor public static var scenes: [GalleryScene] {
        let pieces: [(String, CGFloat, @MainActor () -> AnyView)] = [
            ("design-colours", 300, { AnyView(Swatches()) }),
            ("design-type", 470, { AnyView(TypeScale()) }),
            ("design-agent-tiles", 540, { AnyView(AgentTiles()) }),
            ("design-icons", 560, { AnyView(IconSheet()) }),
            ("design-file-types", 120, { AnyView(FileTypes()) }),
            ("design-status", 120, { AnyView(StatusSheet()) }),
            ("design-mascot", 200, { AnyView(MascotSheet()) }),
            ("design-projects", 120, { AnyView(ProjectStrip()) }),
            ("design-toast", 240, {
                AnyView(Color.clear.toast(.constant(Toast("Mentioned in Fix the flaky login test", actionTitle: "Go to chat") {})))
            }),
            ("design-stale-strip", 160, {
                AnyView(VStack(spacing: Space.l) {
                    StaleStrip(mac: mac, asOf: 1_762_512_120_000)
                    StaleStrip(mac: mac)
                    Spacer(minLength: 0)
                })
            }),
            ("design-placeholder-action", 400, {
                AnyView(Placeholder("Can't reach \(mac)", systemImage: "wifi.slash", detail: "Changes show here once it's back.") {})
            }),
        ]
        let backgrounds: [(String, Bool, Dither, CGFloat, Dither?)] = [
            ("design-bg-home", false, .home(dark: false), 420, nil), ("design-bg-home-dark", true, .home(dark: true), 420, nil),
        ] + ["codex", "cursor", "opencode", "claude", "antigravity", "omp"].flatMap { agent in
            [false, true].map { dark in
                (dark ? "design-bg-new-\(agent)-dark" : "design-bg-new-\(agent)", dark, Dither.newSession(agent, dark: dark), 470, Dither.composerGlow(agent, dark: dark))
            }
        }
        return pieces.flatMap { name, height, piece in
            [false, true].map { dark in
                GalleryScene(dark ? "\(name)-dark" : name, size: CGSize(width: 393, height: height), dark: dark) {
                    AnyView(piece().frame(maxWidth: .infinity, maxHeight: .infinity).screenBackground().preferredColorScheme(dark ? .dark : .light))
                }
            }
        } + backgrounds.map { name, dark, dither, height, glow in
            GalleryScene(name, size: CGSize(width: 393, height: 852), dark: dark) {
                AnyView(
                    Color.clear
                        .ditherBackground(dither, height: height)
                        .overlay(alignment: .top) {
                            if let glow { DitherBackground(glow).frame(height: 300).offset(y: 496) }
                        }
                        .frame(maxWidth: .infinity, maxHeight: .infinity).screenBackground().preferredColorScheme(dark ? .dark : .light))
            }
        }
    }
}

@MainActor
private struct Swatches: View {
    let tokens: [(String, Token)] = [
        ("bg", Palette.bg), ("surface", Palette.surface), ("line", Palette.line), ("fill", Palette.fill), ("text", Palette.text),
        ("text-2", Palette.text2), ("text-3", Palette.text3), ("accent", Palette.accent), ("green", Palette.greenBar), ("red", Palette.redBar),
        ("amber", Palette.amberDot), ("add-bg", Palette.greenBackground), ("del-bg", Palette.redBackground), ("code-bg", Palette.codeBackground),
        ("terminal", Palette.terminal),
    ]

    var body: some View {
        LazyVGrid(columns: Array(repeating: GridItem(.flexible(), spacing: Space.s), count: 5), spacing: Space.m) {
            ForEach(tokens, id: \.0) { name, token in
                VStack(alignment: .leading, spacing: Space.xs) {
                    RoundedRectangle(cornerRadius: Radius.small, style: .continuous).fill(token.color).frame(height: 40)
                        .overlay(RoundedRectangle(cornerRadius: Radius.small, style: .continuous).strokeBorder(Palette.line.color))
                    Text(name).font(Typography.meta).foregroundStyle(Palette.text2.color)
                }
            }
        }
        .padding(Space.l)
    }
}

@MainActor
private struct TypeScale: View {
    let steps: [(String, TextStyle, String)] = [
        ("Large title", .largeTitle, "Sessions"), ("Title", .title, "Pair with your Mac"), ("Headline", .headline, "Wallet connect retry loop"),
        ("Row title", .rowTitle, "Flight map arc rendering"), ("Body", .body, "I'll add exponential backoff to the retry."),
        ("Group header", .groupHeader, "Up next"), ("Footnote", .footnote, "Worked for 2m 12s"), ("Meta", .meta, "Ferry · 3 files · 2m"),
        ("Micro", .micro, "Sessions  Settings"), ("Branch", .branch, "fix/wallet-retry · src/lib/connect.ts"), ("Code", .code, "await retry(connect, { tries: 3 })"),
    ]

    var body: some View {
        VStack(alignment: .leading, spacing: Space.s) {
            ForEach(steps, id: \.0) { name, style, sample in
                HStack(alignment: .firstTextBaseline) {
                    Text(name).font(Typography.meta).foregroundStyle(Palette.text3.color).frame(width: 84, alignment: .leading)
                    Text(sample).textStyle(style).foregroundStyle(Palette.text.color).lineLimit(1)
                }
            }
            HStack(spacing: Space.s) {
                DiffStat(added: 45, removed: 2)
                MetaLine([.project("Ferry"), .branch("fix/wallet-retry"), .text("2m")])
            }
        }
        .padding(Space.l)
    }
}

@MainActor
private struct AgentTiles: View {
    var body: some View {
        VStack(alignment: .leading, spacing: 10) {
            ForEach(AgentName.allCases, id: \.self) { agent in
                HStack(spacing: 14) {
                    ForEach([16, 20, 28, 44] as [CGFloat], id: \.self) { size in AgentTile(agent.rawValue, size: size).frame(width: 44) }
                    AgentTile(agent.rawValue, size: 28, running: true).frame(width: 44)
                    Text(AgentName.full(agent.rawValue) ?? "").font(Typography.meta).foregroundStyle(Palette.text2.color)
                }
            }
        }
        .padding(Space.l)
    }
}

@MainActor
private struct IconSheet: View {
    var body: some View {
        LazyVGrid(columns: Array(repeating: GridItem(.flexible()), count: 8), spacing: 14) {
            ForEach(Icon.allCases, id: \.self) { icon in
                VStack(spacing: 3) {
                    icon.image(size: 20).font(.system(size: 17)).foregroundStyle(Palette.text.color).frame(height: 22)
                    Text(icon.rawValue).font(.system(size: 7)).foregroundStyle(Palette.text3.color).lineLimit(1)
                }
            }
        }
        .padding(Space.l)
    }
}

@MainActor
private struct FileTypes: View {
    let paths = ["a.ts", "a.tsx", "a.js", "a.json", "a.md", "a.css", "a.html", "a.swift", "a.py", "a.rs", "a.go", "a.yml", "a.sh", "a.png", "a.svg", "Makefile"]

    var body: some View {
        VStack(spacing: Space.m) {
            HStack(spacing: Space.s) { ForEach(paths.prefix(8), id: \.self) { FileTypeIcon($0, size: 28) } }
            HStack(spacing: Space.s) {
                ForEach(paths.dropFirst(8), id: \.self) { FileTypeIcon($0, size: 28) }
                FileTypeIcon("src", folder: true, size: 28)
            }
        }
        .padding(Space.l)
    }
}

@MainActor
private struct StatusSheet: View {
    var body: some View {
        VStack(alignment: .leading, spacing: Space.m) {
            HStack(spacing: Space.l) {
                ForEach([Status.working, .needsYou, .done, .failed, .idle], id: \.self) { StatusGlyph($0) }
                StatusGlyph(.queued)
                StatusGlyph(.paused)
                Seal()
                Seal(size: 24)
                StatusTrailing(.needsYou)
            }
            HStack(spacing: Space.m) {
                ForEach([("online", Dot.online), ("reconnecting", Dot.reconnecting), ("offline", Dot.offline), ("unread", Dot.unread)], id: \.0) { name, token in
                    HStack(spacing: 6) {
                        Dot(token)
                        Text(name).font(Typography.body).foregroundStyle(Palette.text.color)
                    }
                }
            }
        }
        .padding(Space.l)
    }
}

@MainActor
private struct MascotSheet: View {
    var body: some View {
        HStack(spacing: Space.xl) {
            Mascot(.waiting, size: 72)
            Mascot(.happy, size: 72)
            Mascot(.stuck, size: 72)
            Seal(size: 32, disc: true)
        }
    }
}

@MainActor
private struct ProjectStrip: View {
    var body: some View {
        HStack(alignment: .top, spacing: 10) {
            ProjectTile(.icon(.layers), name: "All", selected: true)
            ProjectTile(.icon(.sessions), name: "Threads")
            Rectangle().fill(Palette.text.color.opacity(0.2)).frame(width: 1, height: 32).padding(.top, 12)
            ProjectTile(.pixel(.rocket), name: "Ferry")
            ProjectTile(.pixel(.books), name: "Atlas")
            ProjectTile(.initial("Lumen"), name: "Lumen")
        }
        .padding(.horizontal, Space.l)
        .frame(maxWidth: .infinity, alignment: .leading)
    }
}

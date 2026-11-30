import Domain
import SwiftUI

// Names from before the redesign, mapped onto its tokens and components so every screen restyles at once. Move off
// them as each screen is rebuilt; this file goes once nothing uses it.

extension Palette {
    public static let textBody = text
    public static let text4 = text3
    public static let text5 = text3
    public static let text6 = line2
    public static let onText = textInverse

    public static let background = bg
    public static let surfaceRaised = popover
    public static let well = codeBackground
    public static let shadow = Token(0x14141224, 0x00000066)

    public static let fill1 = fill2
    public static let fill3 = fill
    public static let fill4 = press
    public static let hairline = line
    public static let separator = line
    public static let separatorStrong = line2
    public static let selection = accentLine
    public static let rowSelected = fill2

    public static let accentTint = accentBackground
    public static let link = accent
    public static let goalText = accent
    public static let goalBackground = accentBackground

    public static let waitingText = amber
    public static let waitingDot = amberDot
    public static let onWaiting = Token.fixed(0x1A1306FF)
    public static let waitingBackground = amberBackground
    public static let failedText = red
    public static let failedBackground = redBackground
    public static let successText = green
    public static let successBackground = greenBackground
    public static let working = accent
    public static let merged = accent
    public static let modified = amber
    public static let teal = Token(0x0E7C86FF, 0x0BD8B6FF)

    public static let rail = line
    public static let bubble = fill
    public static let mention = accent
    public static let command = accent

    public static let diffAddBackground = greenBackground
    public static let diffAddGutter = Token(0x2DA44E29, 0x3FB46138)
    public static let diffAddText = green
    public static let diffDelBackground = redBackground
    public static let diffDelGutter = Token(0xE5534B29, 0xE5534B38)
    public static let diffDelText = red
    public static let diffAddWord = Token(0x2DA44E40, 0x3FB46166)
    public static let diffDelWord = Token(0xE5534B40, 0xE5534B66)
    public static let diffHunkBackground = fill2
    public static let diffHunkText = text2

    public static let graphHead = accent
    public static let graphUpstream = Token(0x652D90FF, 0xAD80D7FF)
    public static let graphBase = Token.fixed(0xEA5C00FF)
    public static let graphLanes: [Token] = [.fixed(0xFFB000FF), .fixed(0xDC267FFF), .fixed(0x994F00FF), .fixed(0x40B0A6FF), .fixed(0xB66DFFFF)]

    public static let markdownText = text
    public static let markdownText2 = text2
    public static let markdownGrid = line
    public static let markdownAside = fill2
    public static let markdownCodeBackground = codeBackground
    public static let markdownCodeBorder = line
}

extension Typography {
    public static let title3 = headline
    public static let callout = body
    public static let subheadline = body
    public static let caption = meta
    public static let captionStrong = TextStyle.meta.weight(.semibold).font
    public static let caption2 = Font.system(size: 11)
    public static let codeSmall = TextStyle.branch.weight(.regular).font
}

extension Radius {
    /// Inline code.
    public static let chip: CGFloat = 5
    public static let float: CGFloat = popover
}

extension View {
    /// Use `GroupCard`.
    public func groupedCard() -> some View {
        padding(.vertical, Space.xs).cardBackground().padding(.horizontal, Space.l)
    }

    /// Use `SectionHeader`.
    public func sectionTitle() -> some View {
        font(Typography.groupHeader).foregroundStyle(Palette.text2.color).textCase(nil)
    }
}

/// Use `ActionButtonStyle`: primary is `.primary`, the quiet one `.secondary`; compact is `.small`.
public struct CapsuleButtonStyle: ButtonStyle {
    let primary: Bool
    let compact: Bool

    public init(primary: Bool = true, compact: Bool = false) {
        self.primary = primary
        self.compact = compact
    }

    public func makeBody(configuration: Configuration) -> some View {
        ActionButtonStyle(primary ? .primary : .secondary, size: compact ? .small : .regular, shape: .capsule).makeBody(configuration: configuration)
    }
}

/// Use `Chip`, or a `StatusGlyph` for a status: status is a dot or glyph, never a coloured chip.
@MainActor
public struct Pill: View {
    public enum Tone: Hashable, Sendable {
        case neutral, waiting, ink, failed, success, working, accent
    }

    let text: String
    let tone: Tone
    let systemImage: String?
    let dot: Bool

    public init(_ text: String, tone: Tone = .neutral, systemImage: String? = nil, dot: Bool = false) {
        self.text = text
        self.tone = tone
        self.systemImage = systemImage
        self.dot = dot
    }

    public var body: some View {
        HStack(spacing: 5) {
            if dot { Circle().fill(Self.colors(tone).text.color).frame(width: 6, height: 6) }
            if let systemImage { Image(systemName: systemImage).imageScale(.small) }
            Text(text).lineLimit(1)
        }
        .font(Typography.meta.weight(.medium))
        .foregroundStyle(Self.colors(tone).text.color)
        .padding(.horizontal, 9)
        .frame(height: 24)
        .background(Self.colors(tone).fill.color, in: Capsule())
    }

    public static func colors(_ tone: Tone) -> (text: Token, fill: Token) {
        switch tone {
        case .neutral: (Palette.text, Palette.fill)
        case .waiting: (Palette.amber, Palette.amberBackground)
        case .failed: (Palette.red, Palette.redBackground)
        case .success: (Palette.green, Palette.greenBackground)
        case .ink: (Palette.text, Palette.fill)
        case .working, .accent: (Palette.accent, Palette.accentBackground)
        }
    }
}

/// Use `EmptyState`.
@MainActor
public struct Placeholder: View {
    let title: String
    let systemImage: String
    let detail: String?
    let actionTitle: String
    let action: (() -> Void)?

    public init(_ title: String, systemImage: String, detail: String? = nil, actionTitle: String = "Try Again", action: (() -> Void)? = nil) {
        self.title = title
        self.systemImage = systemImage
        self.detail = detail
        self.actionTitle = actionTitle
        self.action = action
    }

    public var body: some View {
        EmptyState(
            title, figure: { Image(systemName: systemImage).font(.system(size: 28)).foregroundStyle(Palette.text3.color) }, detail: detail,
            actionTitle: action == nil ? nil : actionTitle, action: action)
        .padding(Space.xxl)
        .frame(maxWidth: .infinity, maxHeight: .infinity)
        .screenBackground()
    }
}

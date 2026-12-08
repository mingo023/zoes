import Domain
import SwiftUI

/// A bot's face as the desktop's `ui::bot_face`: the mascot's body in the bot's tone, its eyes, and an antenna light that
/// says what the bot is doing. The art keeps the mascot's 200-unit box, cropped to the body's 176 so it fills the square.
@MainActor
public struct BotFaceView: View {
    let face: BotFace
    let size: CGFloat
    let light: BotFace.Light
    let dim: Bool

    /// From 20 points up the antenna carries the light; the 16-point face has none.
    public init(_ face: BotFace, size: CGFloat = 36, light: BotFace.Light = .off, dim: Bool = false) {
        self.face = face
        self.size = size
        self.light = light
        self.dim = dim
    }

    public var body: some View {
        Canvas { canvas, box in
            Self.draw(face, light: light, lit: size >= 20, in: &canvas, size: box.width)
        }
        .frame(width: size, height: size)
        .opacity(dim ? 0.55 : 1)
        .accessibilityHidden(true)
    }

    private nonisolated static let eyes = Token.fixed(0xF7F6F2FF)
    private nonisolated static let lamp = CGPoint(x: 131, y: 19)

    nonisolated static func lampColor(_ light: BotFace.Light, tone: BotFace.Tone) -> Token {
        switch light {
        case .off:
            let (r, g, b, _) = Token.components(tone.hex << 8 | 0xFF)
            func dark(_ c: Double) -> UInt32 { UInt32((c * 0.68 * 255).rounded()) }
            return .fixed(dark(r) << 24 | dark(g) << 16 | dark(b) << 8 | 0xFF)
        case .waiting: return Palette.waiting
        case .working: return Palette.working
        case .failed: return Palette.failed
        }
    }

    nonisolated static func draw(_ face: BotFace, light: BotFace.Light, lit: Bool, in canvas: inout GraphicsContext, size: CGFloat) {
        func color(_ token: Token, _ opacity: Double = 1) -> GraphicsContext.Shading {
            let (r, g, b, _) = Token.components(token.light)
            return .color(Color(red: r, green: g, blue: b, opacity: opacity))
        }
        let k = size / 176
        canvas.scaleBy(x: k, y: k)
        canvas.translateBy(x: -14, y: 0)
        let tone = color(.fixed(face.tone.hex << 8 | 0xFF))
        var antenna = Path()
        antenna.move(to: CGPoint(x: 110, y: 48))
        antenna.addCurve(to: CGPoint(x: 127, y: 23), control1: CGPoint(x: 112, y: 36), control2: CGPoint(x: 118, y: 28))
        canvas.stroke(antenna, with: tone, style: StrokeStyle(lineWidth: 7, lineCap: .round))
        canvas.fill(circle(lamp, 11), with: tone)
        canvas.fill(MascotLook.bodyPath, with: tone)
        if lit {
            let lampToken = lampColor(light, tone: face.tone)
            if light != .off {
                var glow = canvas
                glow.addFilter(.blur(radius: 5))
                glow.fill(circle(lamp, 8), with: color(lampToken, 0.6))
            }
            canvas.fill(circle(lamp, 6.5), with: color(lampToken))
        }
        drawEyes(face.eyes, in: &canvas, with: color(eyes))
    }

    private nonisolated static func drawEyes(_ eyes: BotFace.Eyes, in canvas: inout GraphicsContext, with shading: GraphicsContext.Shading) {
        func stroke(_ path: Path, _ width: CGFloat) {
            canvas.stroke(path, with: shading, style: StrokeStyle(lineWidth: width, lineCap: .round, lineJoin: .round))
        }
        func pill(_ x: CGFloat, _ y: CGFloat) -> Path {
            Path(roundedRect: CGRect(x: x, y: y, width: 21, height: 44), cornerRadius: 10.5)
                .applying(rotation(8, about: CGPoint(x: x + 10.5, y: y + 22)))
        }
        func smile(_ x: CGFloat, _ y: CGFloat, about: CGPoint) -> Path {
            var p = Path()
            p.move(to: CGPoint(x: x, y: y))
            p.addQuadCurve(to: CGPoint(x: x + 22, y: y), control: CGPoint(x: x + 11, y: y - 17))
            return p.applying(rotation(8, about: about))
        }
        func bar(_ y: CGFloat, centre: CGPoint) -> Path {
            var p = Path()
            p.move(to: CGPoint(x: centre.x - 10.5, y: y))
            p.addLine(to: CGPoint(x: centre.x + 10.5, y: y))
            return p.applying(rotation(8, about: centre))
        }
        switch eyes {
        case .mascot:
            canvas.fill(pill(76, 76), with: shading)
            canvas.fill(pill(112, 78), with: shading)
        case .happy:
            stroke(smile(75, 104, about: CGPoint(x: 86, y: 98)), 10)
            stroke(smile(111, 106, about: CGPoint(x: 122, y: 100)), 10)
        case .sleepy:
            stroke(bar(101, centre: CGPoint(x: 86.5, y: 101)), 9)
            stroke(bar(103, centre: CGPoint(x: 122.5, y: 103)), 9)
        case .dots:
            canvas.fill(circle(CGPoint(x: 86.5, y: 99), 8), with: shading)
            canvas.fill(circle(CGPoint(x: 122.5, y: 101), 8), with: shading)
        case .wide:
            for c in [CGPoint(x: 86.5, y: 98), CGPoint(x: 122.5, y: 100)] {
                canvas.fill(Path(ellipseIn: CGRect(x: c.x - 13, y: c.y - 19, width: 26, height: 38)).applying(rotation(8, about: c)), with: shading)
            }
        case .wink:
            canvas.fill(pill(76, 76), with: shading)
            stroke(smile(111, 106, about: CGPoint(x: 122, y: 100)), 10)
        case .squint:
            var left = Path()
            left.move(to: CGPoint(x: 79, y: 89))
            left.addLine(to: CGPoint(x: 95, y: 99))
            left.addLine(to: CGPoint(x: 79, y: 109))
            var right = Path()
            right.move(to: CGPoint(x: 130, y: 91))
            right.addLine(to: CGPoint(x: 114, y: 101))
            right.addLine(to: CGPoint(x: 130, y: 111))
            stroke(left, 9)
            stroke(right, 9)
        case .round:
            canvas.fill(circle(CGPoint(x: 86.5, y: 99), 13), with: shading)
            canvas.fill(circle(CGPoint(x: 122.5, y: 101), 13), with: shading)
        }
    }

    private nonisolated static func circle(_ c: CGPoint, _ r: CGFloat) -> Path {
        Path(ellipseIn: CGRect(x: c.x - r, y: c.y - r, width: r * 2, height: r * 2))
    }

    private nonisolated static func rotation(_ degrees: CGFloat, about c: CGPoint) -> CGAffineTransform {
        CGAffineTransform(translationX: c.x, y: c.y).rotated(by: degrees * .pi / 180).translatedBy(x: -c.x, y: -c.y)
    }
}

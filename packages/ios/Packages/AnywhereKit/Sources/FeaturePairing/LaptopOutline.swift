import SwiftUI

/// The 1.4 header's laptop: a screen over its base line, drawn as a thin outline.
struct LaptopOutline: Shape {
    func path(in rect: CGRect) -> Path {
        var path = Path()
        let screen = CGRect(x: rect.minX + rect.width * 0.1, y: rect.minY, width: rect.width * 0.8, height: rect.height * 0.8)
        path.addRoundedRect(in: screen, cornerSize: CGSize(width: 3, height: 3), style: .continuous)
        path.move(to: CGPoint(x: rect.minX, y: rect.maxY))
        path.addLine(to: CGPoint(x: rect.maxX, y: rect.maxY))
        return path
    }
}

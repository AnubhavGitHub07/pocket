import SwiftUI

/// The bus from the app icon, on a 24-point grid, to stroke.
struct BusGlyph: Shape {
    func path(in rect: CGRect) -> Path {
        let scale = min(rect.width, rect.height) / 24
        let origin = CGPoint(x: rect.midX - 12 * scale, y: rect.midY - 12 * scale)
        func p(_ x: CGFloat, _ y: CGFloat) -> CGPoint {
            CGPoint(x: origin.x + x * scale, y: origin.y + y * scale)
        }
        var path = Path()
        path.addRoundedRect(
            in: CGRect(origin: p(4, 3), size: CGSize(width: 16 * scale, height: 15 * scale)),
            cornerSize: CGSize(width: 3 * scale, height: 3 * scale)
        )
        path.move(to: p(4, 11)); path.addLine(to: p(20, 11))
        path.move(to: p(8, 21)); path.addLine(to: p(9, 18))
        path.move(to: p(16, 21)); path.addLine(to: p(15, 18))
        for x in [8.5, 15.5] {
            path.addEllipse(in: CGRect(origin: p(x - 0.6, 14.5 - 0.6), size: CGSize(width: 1.2 * scale, height: 1.2 * scale)))
        }
        return path
    }
}

/// The app icon, drawn: the bus on OBA green.
struct AppIconTile: View {
    var body: some View {
        BusGlyph()
            .stroke(.white, style: StrokeStyle(lineWidth: 2.6, lineCap: .round, lineJoin: .round))
            .frame(width: 40, height: 40)
            .frame(width: 72, height: 72)
            .background(Color.brandFill, in: .rect(cornerRadius: 18))
            .accessibilityHidden(true)
    }
}

import SwiftUI
import UIKit

/// OneBusAway Pocket's few colours. Each has a dark-mode variant chosen to
/// keep at least 4.5:1 contrast on the system backgrounds.
extension Color {
    /// OBA green behind white text (6.3:1 in both modes).
    static let brandFill = Color(red: 0x3B / 255, green: 0x6E / 255, blue: 0x1A / 255)
    static let statusEarly = Color(light: 0xC0262D, dark: 0xFF7B80)
    static let statusLate = Color(light: 0x1F5FBF, dark: 0x7AB4FF)
    static let statusOnTime = Color(light: 0x1E7B34, dark: 0x5DD47A)
    static let statusScheduled = Color(light: 0x6C6C70, dark: 0xAEAEB2)

    init(light: UInt32, dark: UInt32) {
        self.init(uiColor: UIColor { traits in
            UIColor(rgb: traits.userInterfaceStyle == .dark ? dark : light)
        })
    }

    init(_ rgb: RGB) {
        self.init(red: Double(rgb.red) / 255, green: Double(rgb.green) / 255, blue: Double(rgb.blue) / 255)
    }

    static func tone(_ tone: ArrivalTone) -> Color {
        switch tone {
        case .early: .statusEarly
        case .late: .statusLate
        case .onTime: .statusOnTime
        case .scheduled, .muted: .statusScheduled
        }
    }
}

private extension UIColor {
    convenience init(rgb: UInt32) {
        self.init(
            red: CGFloat(rgb >> 16 & 0xFF) / 255,
            green: CGFloat(rgb >> 8 & 0xFF) / 255,
            blue: CGFloat(rgb & 0xFF) / 255,
            alpha: 1
        )
    }
}

extension View {
    /// The big green button: "Try It with Seattle", "Show the Map".
    func primaryButton() -> some View {
        buttonStyle(.borderedProminent)
            .controlSize(.large)
            .buttonBorderShape(.roundedRectangle(radius: 14))
            .tint(.brandFill)
    }

    /// The lighter button beside or below it: "Use My Agency's Feeds".
    func secondaryButton() -> some View {
        buttonStyle(.bordered)
            .controlSize(.large)
            .buttonBorderShape(.roundedRectangle(radius: 14))
    }
}

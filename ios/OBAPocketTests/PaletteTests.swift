import Testing
import UIKit
@testable import OBAPocket

/// The app's colours meet WCAG AA (4.5:1 for text) on the backgrounds
/// they're drawn on, in light and dark mode, and AAA (7:1) with Increase
/// Contrast.
struct PaletteTests {
    /// systemBackground, secondarySystemBackground (panels), and the
    /// grouped list's cells.
    let lightBackgrounds = [RGB(0xFF, 0xFF, 0xFF), RGB(0xF2, 0xF2, 0xF7)]
    let darkBackgrounds = [RGB(0, 0, 0), RGB(0x1C, 0x1C, 0x1E), RGB(0x2C, 0x2C, 0x2E)]

    @Test(arguments: Palette.text.keys.sorted())
    func textColorsAreReadable(_ name: String) throws {
        let shades = try #require(Palette.text[name])
        for background in lightBackgrounds {
            #expect(shades.light.contrast(with: background) >= 4.5, "\(name) light")
            #expect(shades.lightHighContrast.contrast(with: background) >= 7, "\(name) light, high contrast")
        }
        for background in darkBackgrounds {
            #expect(shades.dark.contrast(with: background) >= 4.5, "\(name) dark")
            #expect(shades.darkHighContrast.contrast(with: background) >= 7, "\(name) dark, high contrast")
        }
    }

    @Test func whiteTextOnTheBrandGreen() {
        #expect(RGB.white.contrast(with: Palette.brand.light) >= 4.5)
        #expect(RGB.white.contrast(with: Palette.brand.lightHighContrast) >= 7)
    }

    @Test(arguments: [(false, false), (true, false), (false, true), (true, true)])
    func accentColorAssetMatchesThePalette(dark: Bool, highContrast: Bool) throws {
        let asset = try #require(UIColor(named: "AccentColor"))
        let traits = UITraitCollection { traits in
            traits.userInterfaceStyle = dark ? .dark : .light
            traits.accessibilityContrast = highContrast ? .high : .normal
        }
        var (r, g, b, a) = (CGFloat(0), CGFloat(0), CGFloat(0), CGFloat(0))
        asset.resolvedColor(with: traits).getRed(&r, green: &g, blue: &b, alpha: &a)
        let expected = Palette.accent.rgb(dark: dark, highContrast: highContrast)
        #expect(RGB(UInt8((r * 255).rounded()), UInt8((g * 255).rounded()), UInt8((b * 255).rounded())) == expected)
    }

    /// The system's secondary and tertiary greys are lighter than 4.5:1 on
    /// white: views use `Color.secondaryText` instead. Checked here so a new
    /// view can't pick them up by habit. (`Color(.systemGray…)` isn't
    /// checked: the app uses it only for fills and strokes, not text.)
    @Test func viewsDontUseTheSystemsLighterGreys() throws {
        let root = URL(filePath: #filePath).deletingLastPathComponent().appending(path: "..").standardizedFileURL
        let pattern = try Regex(#"\.(secondary|tertiary|quaternary)\b|(secondary|tertiary|quaternary)Label\b|placeholderText\b|\.(gray|lightGray)\b"#)
        var found: [String] = []
        var scanned = 0
        for folder in ["OBAPocket", "OBAPocketWidget"] {
            let files = try #require(FileManager.default.enumerator(at: root.appending(path: folder), includingPropertiesForKeys: nil))
            for case let file as URL in files where file.pathExtension == "swift" {
                scanned += 1
                let lines = try String(contentsOf: file, encoding: .utf8).split(separator: "\n", omittingEmptySubsequences: false)
                for (number, line) in lines.enumerated() {
                    let code = line.trimmingCharacters(in: .whitespaces)
                    if !code.hasPrefix("//"), code.contains(pattern) {
                        let path = file.standardizedFileURL.path.replacingOccurrences(of: root.path + "/", with: "")
                        found.append("\(path):\(number + 1): \(code)")
                    }
                }
            }
        }
        #expect(scanned > 10, "The views weren't found where the test looks.")
        #expect(found.isEmpty, "Use Color.secondaryText:\n\(found.joined(separator: "\n"))")
    }

    @Test func rgbContrastMatchesWCAG() {
        #expect(abs(RGB.black.contrast(with: .white) - 21) < 0.01)
        #expect(RGB.white.contrast(with: .white) == 1)
    }
}

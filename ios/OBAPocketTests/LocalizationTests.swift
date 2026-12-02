import Foundation
import Testing
@testable import OBAPocket

/// The string catalogs: every string is translated into every language the
/// app lists, with the same placeholders as the English.
struct LocalizationTests {
    /// The app's languages: OneBusAway's (wayfinder's), as Apple names them.
    static let languages: Set<String> = [
        "en", "am", "ar", "es", "fa", "fil", "fr", "hi", "ht", "ja", "km", "ko", "lo", "om", "pa",
        "pl", "pt", "ru", "sm", "so", "ti", "uk", "vi", "zh-Hans", "zh-Hant",
    ]

    static let catalogs = ["Localizable", "InfoPlist"]

    @Test func infoPlistListsTheLanguages() throws {
        let listed = try #require(Bundle.main.object(forInfoDictionaryKey: "CFBundleLocalizations") as? [String])
        #expect(Set(listed) == Self.languages)
        #expect(listed.count == Self.languages.count)
    }

    @Test func theAppIsBuiltWithEveryLanguage() {
        #expect(Set(Bundle.main.localizations).isSuperset(of: Self.languages))
    }

    @Test(arguments: catalogs)
    func everyStringIsTranslatedEverywhere(_ name: String) throws {
        let catalog = try Catalog(name)
        #expect(catalog.sourceLanguage == "en")
        #expect(!catalog.strings.isEmpty)
        for (key, entry) in catalog.strings where entry.shouldTranslate != false {
            let english = try #require(entry.localizations?["en"], "no English for \(key)")
            let expected = english.placeholders(otherOnly: true)
            for language in Self.languages {
                guard let localization = entry.localizations?[language] else {
                    Issue.record("\(name): \(language) is missing \(key)")
                    continue
                }
                #expect(localization.isFilledIn, "\(name): \(language) has an empty or new \(key)")
                #expect(localization.placeholders(otherOnly: true) == expected,
                        "\(name): \(language) placeholders differ for \(key)")
                for (form, text) in localization.pluralForms where form != "other" {
                    let found = placeholders(in: text)
                    // A singular or dual may leave the number out ("one minute").
                    #expect(found.isEmpty || found == expected,
                            "\(name): \(language) [\(form)] placeholders differ for \(key)")
                }
            }
        }
    }

    @Test func pluralKeysVaryByPluralInEnglish() throws {
        let catalog = try Catalog("Localizable")
        for (key, entry) in catalog.strings where key.contains("%lld") {
            let english = try #require(entry.localizations?["en"])
            #expect(english.pluralForms["one"] != nil && english.pluralForms["other"] != nil, "\(key) needs one and other")
        }
    }

    @Test func theBrandIsNeverTranslated() throws {
        let catalog = try Catalog("InfoPlist")
        let name = try #require(catalog.strings["CFBundleDisplayName"])
        for language in Self.languages {
            #expect(name.localizations?[language]?.stringUnit?.value == "OBA Pocket", "\(language)")
        }
        for (key, entry) in try Catalog("Localizable").strings {
            for brand in ["OBA Pocket", "OneBusAway"] where key.contains(brand) {
                for (language, localization) in entry.localizations ?? [:] {
                    for text in localization.allTexts {
                        #expect(text.contains(brand), "\(language): keep \(brand) in \(key)")
                    }
                }
            }
        }
    }

    @Test func placeholdersAreReadByPosition() {
        #expect(placeholders(in: "%@ to %@, %lld") == [1: "@", 2: "@", 3: "lld"])
        #expect(placeholders(in: "%2$@ を %1$@") == [1: "@", 2: "@"])
        #expect(placeholders(in: "No placeholders") == [:])
    }
}

/// Placeholders by position: "%@ of %lld" is [1: "@", 2: "lld"].
func placeholders(in text: String) -> [Int: String] {
    var found: [Int: String] = [:]
    var next = 1
    for match in text.matches(of: /%(?:(\d+)\$)?(lld|ld|d|@|f)/) {
        let position = match.1.flatMap { Int($0) } ?? next
        found[position] = String(match.2)
        next += 1
    }
    return found
}

/// The parts of an .xcstrings file the tests read.
private struct Catalog: Decodable {
    struct Entry: Decodable {
        var shouldTranslate: Bool?
        var localizations: [String: Localization]?
    }

    struct Unit: Decodable {
        var state: String
        var value: String
    }

    struct Localization: Decodable {
        var stringUnit: Unit?
        var variations: Variations?

        struct Variations: Decodable {
            var plural: [String: Localization]?
        }

        var pluralForms: [String: String] {
            (variations?.plural ?? [:]).compactMapValues { $0.stringUnit?.value }
        }

        var allTexts: [String] {
            [stringUnit?.value].compactMap(\.self) + Array(pluralForms.values)
        }

        var isFilledIn: Bool {
            let units = [stringUnit].compactMap(\.self) + (variations?.plural ?? [:]).values.compactMap(\.stringUnit)
            return !units.isEmpty && units.allSatisfy { !$0.value.isEmpty && ["translated", "needs_review"].contains($0.state) }
        }

        /// The plain text's placeholders, or (`otherOnly`) the plural
        /// "other" form's.
        func placeholders(otherOnly: Bool) -> [Int: String] {
            if let value = stringUnit?.value { return OBAPocketTests.placeholders(in: value) }
            return OBAPocketTests.placeholders(in: pluralForms["other"] ?? "")
        }
    }

    var sourceLanguage: String
    var strings: [String: Entry]

    init(_ name: String) throws {
        let url = URL(filePath: #filePath)
            .deletingLastPathComponent()
            .appending(path: "../OBAPocket/Support/\(name).xcstrings")
            .standardizedFileURL
        self = try JSONDecoder().decode(Catalog.self, from: Data(contentsOf: url))
    }
}

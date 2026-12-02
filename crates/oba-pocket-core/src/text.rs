//! Text for displays that can't draw every character: a character LCD's
//! ROM is ASCII, and the e-ink board's bitmap fonts are Latin-1. [`fold`]
//! turns what a feed sends into what the display has, so a stop name with
//! an en dash or a curly quote, or a Polish or Czech one, still reads
//! right instead of losing characters.

use alloc::format;
use alloc::string::String;

/// The characters a display can draw.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Charset {
    /// Printable ASCII: an HD44780 character LCD.
    Ascii,
    /// Printable Latin-1 (ISO 8859-1): the board's U8g2 `_tf` fonts.
    Latin1,
}

/// `s` in `charset`: typographic punctuation becomes ASCII (`–` to `-`,
/// `“` to `"`, `…` to `...`), accented letters lose their accents where
/// the charset lacks them, invisible characters go, and anything else
/// becomes `?`.
pub fn fold(s: &str, charset: Charset) -> String {
    let mut out = String::with_capacity(s.len());
    for c in s.chars() {
        match c {
            ' '..='~' => out.push(c),
            // Combining accents (a decomposed `é`), soft hyphens, and
            // zero-width characters.
            '\u{0300}'..='\u{036F}'
            | '\u{00AD}'
            | '\u{200B}'..='\u{200D}'
            | '\u{2060}'
            | '\u{FEFF}' => {}
            // Control characters, and spaces of every width.
            '\0'..='\u{1F}'
            | '\u{7F}'..='\u{A0}'
            | '\u{2000}'..='\u{200A}'
            | '\u{2028}'
            | '\u{2029}'
            | '\u{202F}'
            | '\u{205F}'
            | '\u{3000}' => out.push(' '),
            '\u{2010}'..='\u{2015}' | '\u{2212}' => out.push('-'),
            '\u{2018}'..='\u{201B}' | '\u{2032}' => out.push('\''),
            '\u{201C}'..='\u{201F}' | '\u{2033}' => out.push('"'),
            '\u{2026}' => out.push_str("..."),
            '\u{2022}' => out.push('*'),
            '\u{A1}'..='\u{FF}' if charset == Charset::Latin1 => out.push(c),
            '\u{A1}'..='\u{FF}' => out.push_str(latin1_to_ascii(c)),
            '\u{100}'..='\u{17F}' => out.push_str(latin_extended_a(c)),
            _ => out.push('?'),
        }
    }
    out
}

/// A stop's name in `charset`, or `Stop <id>` when nothing of the name
/// survives (a name in a script the display lacks).
pub fn fold_title(title: &str, stop_id: &str, charset: Charset) -> String {
    let folded = fold(title, charset);
    if folded.chars().any(char::is_alphanumeric) || !title.chars().any(char::is_alphanumeric) {
        folded
    } else {
        format!("Stop {}", fold(stop_id, charset))
    }
}

/// Latin-1's letters and symbols (U+00A1–U+00FF) in ASCII.
fn latin1_to_ascii(c: char) -> &'static str {
    const LETTERS: &[u8; 64] = b"AAAAAA?CEEEEIIIIDNOOOOOxOUUUUY??aaaaaa?ceeeeiiiidnooooo/ouuuuy?y";
    match c {
        '\u{C6}' => "AE",
        '\u{DE}' => "TH",
        '\u{DF}' => "ss",
        '\u{E6}' => "ae",
        '\u{FE}' => "th",
        '\u{AB}' | '\u{BB}' => "\"",
        '\u{B4}' => "'",
        '\u{B7}' => ".",
        '\u{C0}'..='\u{FF}' => ascii_letter(LETTERS[c as usize - 0xC0]),
        _ => "?",
    }
}

/// Latin Extended-A (U+0100–U+017F: Central European, Baltic, Turkish,
/// Maltese letters) in ASCII.
fn latin_extended_a(c: char) -> &'static str {
    const LETTERS: &[u8; 128] = b"AaAaAaCcCcCcCcDdDdEeEeEeEeEeGgGgGgGgHhHhIiIiIiIiIi??JjKkkLlLlLlLlLlNnNnNnnNnOoOoOo??RrRrRrSsSsSsSsTtTtTtUuUuUuUuUuUuWwYyYZzZzZzs";
    match c {
        '\u{132}' => "IJ",
        '\u{133}' => "ij",
        '\u{152}' => "OE",
        '\u{153}' => "oe",
        _ => ascii_letter(LETTERS[c as usize - 0x100]),
    }
}

fn ascii_letter(b: u8) -> &'static str {
    const ALL: &str = "?ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz/";
    ALL.find(b as char).map_or("?", |i| &ALL[i..=i])
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn turns_typographic_punctuation_into_ascii() {
        let s = "Downtown \u{2013} Westlake \u{201C}Express\u{201D} Joe\u{2019}s\u{2026}";
        let want = "Downtown - Westlake \"Express\" Joe's...";
        assert_eq!(fold(s, Charset::Ascii), want);
        assert_eq!(fold(s, Charset::Latin1), want);
    }

    #[test]
    fn keeps_latin1_where_the_fonts_have_it_and_strips_accents_elsewhere() {
        assert_eq!(
            fold("Mont-Royal / Côte-des-Neiges", Charset::Latin1),
            "Mont-Royal / Côte-des-Neiges"
        );
        assert_eq!(fold("Côte-des-Neiges", Charset::Ascii), "Cote-des-Neiges");
        assert_eq!(fold("Straße Ærø", Charset::Ascii), "Strasse AEro");
        assert_eq!(fold("Łódź Główna", Charset::Latin1), "Lódz Glówna");
        assert_eq!(fold("Łódź Główna", Charset::Ascii), "Lodz Glowna");
        assert_eq!(
            fold("Œuvre Ĳssel Şişli", Charset::Ascii),
            "OEuvre IJssel Sisli"
        );
        // A decomposed é (e and a combining accent) loses only the accent.
        assert_eq!(fold("Cafe\u{301}", Charset::Ascii), "Cafe");
    }

    #[test]
    fn drops_invisible_characters_and_marks_the_rest() {
        assert_eq!(
            fold("3rd\u{A0}Ave\u{AD}\u{200B}\u{FEFF} & Pike", Charset::Ascii),
            "3rd Ave & Pike"
        );
        assert_eq!(fold("Line\t1\n", Charset::Ascii), "Line 1 ");
        assert_eq!(fold("新宿 Station", Charset::Latin1), "?? Station");
        // ASCII is untouched, `~` and `\` included: the LCD driver maps
        // those itself.
        let ascii: String = (' '..='~').collect();
        assert_eq!(fold(&ascii, Charset::Ascii), ascii);
    }

    #[test]
    fn a_title_with_nothing_left_shows_the_stop_id() {
        assert_eq!(fold_title("新宿駅", "S12", Charset::Latin1), "Stop S12");
        assert_eq!(
            fold_title("新宿 Station", "S12", Charset::Latin1),
            "?? Station"
        );
        assert_eq!(fold_title("Côte", "1", Charset::Ascii), "Cote");
        assert_eq!(fold_title("", "1", Charset::Ascii), "");
    }
}

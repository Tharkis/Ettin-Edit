//! Suggestions for the file you just opened or pasted: "This JSON is on one
//! line. Format?" The detectors here are pure; the bar that shows them is in
//! `app/suggest.rs`.

use serde::{Deserialize, Serialize};

use crate::tools::mime::base64_decode;

/// Detectors look at no more than this many bytes of the text.
pub const SCAN_BYTES: usize = 64 * 1024;
/// A paste smaller than this doesn't start the detectors.
pub const PASTE_BYTES: usize = 1024;
/// A minified file has a line at least this long.
const LONG_LINE: usize = 500;

/// What a suggestion is about. The names are stored in settings when a kind
/// is dismissed for good, so they must not change.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Kind {
    MinifiedJson,
    MinifiedXml,
    Jwt,
    Base64,
    Csv,
    MixedLineEndings,
    MixedIndentation,
}

impl Kind {
    pub const ALL: [Kind; 7] = [
        Kind::MinifiedJson,
        Kind::MinifiedXml,
        Kind::Jwt,
        Kind::Base64,
        Kind::Csv,
        Kind::MixedLineEndings,
        Kind::MixedIndentation,
    ];

    /// The name stored in settings.
    pub fn key(self) -> &'static str {
        match self {
            Kind::MinifiedJson => "minified-json",
            Kind::MinifiedXml => "minified-xml",
            Kind::Jwt => "jwt",
            Kind::Base64 => "base64",
            Kind::Csv => "csv",
            Kind::MixedLineEndings => "mixed-line-endings",
            Kind::MixedIndentation => "mixed-indentation",
        }
    }

    pub fn from_key(key: &str) -> Option<Kind> {
        Kind::ALL.into_iter().find(|k| k.key() == key)
    }
}

/// What the detectors are told about the text besides the text itself.
#[derive(Default)]
pub struct Facts<'a> {
    /// The tab's language, such as "JSON" or "Plain Text".
    pub language: &'a str,
    /// The file had more than one kind of line break when it was read.
    pub mixed_line_endings: bool,
    /// The text's full length in bytes, when only part of it is passed.
    pub full_len: usize,
}

/// The first `SCAN_BYTES` of `text`, cut at a character boundary.
pub fn scan_part(text: &str) -> &str {
    if text.len() <= SCAN_BYTES {
        return text;
    }
    let mut end = SCAN_BYTES;
    while !text.is_char_boundary(end) {
        end -= 1;
    }
    &text[..end]
}

/// The most useful suggestion for `text` (already cut with [`scan_part`]),
/// skipping the kinds in `dismissed`.
pub fn detect(text: &str, facts: &Facts, dismissed: &[Kind]) -> Option<Kind> {
    let full = facts.full_len.max(text.len());
    let checks: [(Kind, &dyn Fn() -> bool); 7] = [
        (Kind::Jwt, &|| is_jwt(text)),
        (Kind::Base64, &|| is_base64_blob(text, full)),
        (Kind::MinifiedJson, &|| is_minified_json(text, full)),
        (Kind::MinifiedXml, &|| is_minified_xml(text)),
        (Kind::Csv, &|| is_csv(text, facts.language)),
        (Kind::MixedLineEndings, &|| facts.mixed_line_endings),
        (Kind::MixedIndentation, &|| has_mixed_indentation(text)),
    ];
    checks
        .into_iter()
        .filter(|(k, _)| !dismissed.contains(k))
        .find(|(_, check)| check())
        .map(|(k, _)| k)
}

/// The longest line's length, and how much of the text it is (0 to 1).
fn longest_line(text: &str) -> (usize, f32) {
    let longest = text.split('\n').map(str::len).max().unwrap_or(0);
    let share = if text.is_empty() {
        0.0
    } else {
        longest as f32 / text.trim_end().len().max(1) as f32
    };
    (longest, share)
}

/// JSON with almost everything on one long line. When only the start of a
/// big file is passed, it must be valid as far as it goes.
pub fn is_minified_json(text: &str, full_len: usize) -> bool {
    let trimmed = text.trim();
    if !(trimmed.starts_with('{') || trimmed.starts_with('[')) {
        return false;
    }
    let (longest, share) = longest_line(text);
    if longest < LONG_LINE || share < 0.9 {
        return false;
    }
    match serde_json::from_str::<serde::de::IgnoredAny>(trimmed) {
        Ok(_) => true,
        // Cut off part way through a bigger file: fine if valid so far.
        Err(e) => e.is_eof() && full_len > text.len(),
    }
}

/// XML with almost everything on one long line.
pub fn is_minified_xml(text: &str) -> bool {
    let trimmed = text.trim_start_matches('\u{feff}').trim();
    if !trimmed.starts_with('<') {
        return false;
    }
    let (longest, share) = longest_line(text);
    longest >= LONG_LINE
        && share >= 0.9
        && trimmed.matches("><").count() >= 10
        && trimmed.contains("</")
}

/// The decoded bytes of a Base64 URL part, if it is one.
fn b64url(part: &str) -> Option<Vec<u8>> {
    if part.is_empty()
        || !part
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
    {
        return None;
    }
    base64_decode(part).ok()
}

/// A JSON Web Token: three Base64 URL parts, the first a JSON header with
/// an `alg`.
pub fn is_jwt(text: &str) -> bool {
    let token = text.trim();
    let token = token
        .strip_prefix("Bearer ")
        .or_else(|| token.strip_prefix("bearer "))
        .unwrap_or(token);
    let parts: Vec<&str> = token.split('.').collect();
    if parts.len() != 3 || b64url(parts[1]).is_none() {
        return false;
    }
    // The signature is empty for unsigned tokens.
    if !parts[2].is_empty() && b64url(parts[2]).is_none() {
        return false;
    }
    let Some(header) = b64url(parts[0]) else {
        return false;
    };
    serde_json::from_slice::<serde_json::Value>(&header)
        .ok()
        .and_then(|v| v.as_object().map(|o| o.contains_key("alg")))
        .unwrap_or(false)
}

/// A block of Base64 that decodes to mostly readable text: the whole text,
/// with line breaks allowed.
pub fn is_base64_blob(text: &str, full_len: usize) -> bool {
    let compact: String = text.split_whitespace().collect();
    // Short words are often valid Base64 by chance.
    if compact.len() < 24 || full_len > text.len() {
        return false;
    }
    if !compact.len().is_multiple_of(4)
        || !compact
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'+' | b'/' | b'='))
    {
        return false;
    }
    // Plain words and numbers are valid Base64 too; real Base64 mixes cases
    // and digits.
    let has = |f: fn(&u8) -> bool| compact.bytes().any(|b| f(&b));
    if !(has(u8::is_ascii_lowercase) && has(u8::is_ascii_uppercase) && has(u8::is_ascii_digit)) {
        return false;
    }
    let Ok(bytes) = base64_decode(&compact) else {
        return false;
    };
    let Ok(decoded) = String::from_utf8(bytes) else {
        return false;
    };
    let total = decoded.chars().count();
    let printable = decoded
        .chars()
        .filter(|c| !c.is_control() || matches!(c, '\n' | '\r' | '\t'))
        .count();
    total > 0 && printable * 10 >= total * 8
}

/// Comma, tab or semicolon separated values that aren't already a CSV tab.
/// Markdown tables use `|` and are left alone.
pub fn is_csv(text: &str, language: &str) -> bool {
    if language == "CSV" || language == "TSV" {
        // A .csv file: CsvQuery is the thing to suggest.
        return text.lines().filter(|l| !l.trim().is_empty()).count() >= 2;
    }
    if language != "Plain Text" && !language.is_empty() {
        return false;
    }
    let lines: Vec<&str> = text.lines().filter(|l| !l.trim().is_empty()).collect();
    if lines.len() < 3 || lines.iter().any(|l| l.trim_start().starts_with('|')) {
        return false;
    }
    // looks_like_csv also accepts `|`; ask it about the other separators only.
    let without_pipes = !text.contains('|');
    without_pipes && crate::tools::convert::looks_like_csv(text)
}

/// "JSON" or "XML" when `text` (already cut with [`scan_part`]) is that on
/// one long line. HTML isn't XML here: new line breaks can change how it
/// looks.
pub fn minified_language(text: &str, full_len: usize) -> Option<&'static str> {
    if is_minified_json(text, full_len) {
        Some("JSON")
    } else if is_minified_xml(text) && is_xml(text, full_len > text.len()) {
        Some("XML")
    } else {
        None
    }
}

/// The language of a pasted text (already cut with [`scan_part`]), by its
/// grammar's name. Only clear cases count: prose and code stay Plain Text.
pub fn pasted_language(text: &str, full_len: usize) -> Option<&'static str> {
    let cut = full_len > text.len();
    if is_hl7(text) {
        return Some("HL7");
    }
    if is_json(text, cut) {
        return Some("JSON");
    }
    if is_xml(text, cut) {
        return Some("XML");
    }
    // The other formats go by whole lines.
    let lines = match text.rfind('\n') {
        Some(end) if cut => &text[..end],
        _ => text,
    };
    separated_language(lines).or_else(|| is_markdown(lines).then_some("Markdown"))
}

/// An HL7 v2 message, file or batch. Stricter than
/// [`crate::table::hl7::looks_like`], which takes any separator: prose can
/// start with "MSH is".
fn is_hl7(text: &str) -> bool {
    let text = text.trim_start_matches(|c: char| c.is_whitespace() || c == '\u{feff}');
    ["MSH|", "FHS|", "BHS|"].iter().any(|h| text.starts_with(h))
}

/// A JSON object or list with something in it. `[1]` is as likely a
/// footnote. Text that was cut must be valid as far as it goes.
fn is_json(text: &str, cut: bool) -> bool {
    let text = text.trim();
    if !text.starts_with(['{', '[']) {
        return false;
    }
    match serde_json::from_str::<serde::de::IgnoredAny>(text) {
        Ok(_) => text.contains(['"', ',']),
        Err(e) => cut && e.is_eof(),
    }
}

/// Elements that mean a piece of HTML, when there is no XML declaration.
const HTML_ROOTS: &[&str] = &[
    "a", "article", "b", "body", "button", "div", "h1", "h2", "h3", "h4", "h5", "h6", "head",
    "html", "i", "img", "li", "main", "nav", "ol", "p", "pre", "script", "section", "span",
    "strong", "style", "table", "ul",
];

/// Well-formed XML that isn't HTML. Of text that was cut, only the start
/// can be judged.
fn is_xml(text: &str, cut: bool) -> bool {
    let text = text.trim_start_matches('\u{feff}').trim();
    let Some(inside) = text.strip_prefix('<') else {
        return false;
    };
    let declared = inside.starts_with("?xml");
    let name = |c: char| c.is_ascii_alphanumeric() || matches!(c, '!' | '-' | ':' | '_');
    let end = inside.find(|c: char| !name(c)).unwrap_or(inside.len());
    let root = inside[..end].to_ascii_lowercase();
    if !declared && (root == "!doctype" || HTML_ROOTS.contains(&root.as_str())) {
        return false;
    }
    if cut {
        declared || is_minified_xml(text)
    } else {
        crate::tools::xml::check(text).is_ok()
    }
}

/// CSV or TSV: at least three lines with the same number of separators.
fn separated_language(text: &str) -> Option<&'static str> {
    use crate::tools::convert::separators;
    if !is_csv(text, "Plain Text") {
        return None;
    }
    let lines: Vec<&str> = text.lines().filter(|l| !l.trim().is_empty()).collect();
    let even = |sep: char| {
        let n = separators(lines[0], sep);
        n > 0 && lines.iter().all(|l| separators(l, sep) == n)
    };
    // Indented code has a tab on each line too.
    if even('\t') && !lines.iter().all(|l| l.starts_with('\t')) {
        return Some("TSV");
    }
    let sep = [',', ';'].into_iter().find(|&s| even(s))?;
    // "Paris, France" and "call(a, b);" are prose and code, and a separator
    // only at the end of the line is punctuation.
    let first = lines[0].trim_end();
    let spaced = first.contains(&format!("{sep} "));
    let code = sep == ',' && first.ends_with([';', '{', '(']);
    (!spaced && !code && first.trim_end_matches(sep).contains(sep)).then_some("CSV")
}

/// A Markdown link or image, `[text](address)`. `list[i](x)` is code.
fn has_link(line: &str) -> bool {
    let word = |c: char| c.is_alphanumeric() || matches!(c, '_' | ')' | ']');
    line.match_indices("](").any(|(at, _)| {
        let (before, after) = line.split_at(at);
        match before.rfind('[') {
            Some(open) => after.contains(')') && !before[..open].ends_with(word),
            None => false,
        }
    })
}

/// The level of a Markdown heading line, 1 to 6.
fn heading_level(line: &str) -> Option<usize> {
    let level = line.bytes().take_while(|&b| b == b'#').count();
    ((1..=6).contains(&level) && line[level..].starts_with(' ')).then_some(level)
}

/// A Markdown list item: `- `, `* `, `+ ` or `1. `.
fn is_list_item(line: &str) -> bool {
    let rest = line.trim_start();
    // The `*` lines of a code comment are indented by an odd number.
    if rest.starts_with("* ") {
        return (line.len() - rest.len()).is_multiple_of(2);
    }
    let number = rest.trim_start_matches(|c: char| c.is_ascii_digit());
    rest.starts_with("- ")
        || rest.starts_with("+ ")
        || (number.len() < rest.len() && number.starts_with(". "))
}

/// Markdown with clear signs: fenced code, several headings, or a list or a
/// heading together with each other or with a link.
fn is_markdown(text: &str) -> bool {
    let lines: Vec<&str> = text.lines().map(str::trim_end).collect();
    let (mut headings, mut subheadings, mut items, mut links) = (0, 0, 0, 0);
    let mut fences = 0;
    for (i, line) in lines.iter().enumerate() {
        if line.trim_start().starts_with("```") {
            fences += 1;
            continue;
        }
        // Inside fenced code.
        if fences % 2 == 1 {
            continue;
        }
        if let Some(level) = heading_level(line) {
            // A `#` comment in a script has its code right above or below.
            let above = i == 0 || lines[i - 1].is_empty();
            let next = lines.get(i + 1).copied().unwrap_or("");
            if above && (next.is_empty() || (level > 1 && is_list_item(next))) {
                headings += 1;
                subheadings += usize::from(level > 1);
            }
        } else if is_list_item(line) {
            items += 1;
        }
        links += usize::from(has_link(line));
    }
    fences >= 2
        || (headings >= 2 && subheadings > 0)
        || (headings > 0 && (items >= 2 || links > 0))
        || (items > 0 && links > 0)
}

/// Some lines are indented with tabs and others with spaces.
pub fn has_mixed_indentation(text: &str) -> bool {
    let mut tabs = 0;
    let mut spaces = 0;
    for line in text.lines() {
        if line.trim().is_empty() {
            continue;
        }
        if line.starts_with('\t') {
            tabs += 1;
        } else if line.starts_with("  ") {
            spaces += 1;
        }
    }
    tabs >= 2 && spaces >= 2
}

#[cfg(test)]
mod tests {
    use super::*;

    fn facts() -> Facts<'static> {
        Facts {
            language: "Plain Text",
            ..Default::default()
        }
    }

    fn minified_json(size: usize) -> String {
        let mut s = String::from("{\"data\":[");
        let mut i = 0;
        while s.len() < size {
            if i > 0 {
                s.push(',');
            }
            s += &format!(
                "{{\"id\":{i},\"attributes\":{{\"name\":\"Ada\",\"roles\":[\"admin\",\"dev\"]}}}}"
            );
            i += 1;
        }
        s + "]}"
    }

    #[test]
    fn minified_json_is_found() {
        let json = minified_json(48 * 1024);
        assert_eq!(detect(&json, &facts(), &[]), Some(Kind::MinifiedJson));
        // Only the start of a big file is looked at.
        let big = minified_json(200 * 1024);
        let part = scan_part(&big);
        let f = Facts {
            full_len: big.len(),
            ..facts()
        };
        assert_eq!(detect(part, &f, &[]), Some(Kind::MinifiedJson));
        // Formatted JSON isn't minified.
        let value: serde_json::Value = serde_json::from_str(&json).unwrap();
        let pretty = serde_json::to_string_pretty(&value).unwrap();
        assert_eq!(detect(&pretty, &facts(), &[]), None);
        // Dismissed kinds are skipped.
        assert_eq!(detect(&json, &facts(), &[Kind::MinifiedJson]), None);
    }

    #[test]
    fn broken_json_is_not_minified_json() {
        let json = minified_json(4000);
        let broken = json.replacen(':', "", 3);
        assert!(!is_minified_json(&broken, broken.len()));
    }

    #[test]
    fn minified_xml_is_found() {
        let mut xml = String::from("<?xml version=\"1.0\"?><root>");
        for i in 0..40 {
            xml += &format!("<item id=\"{i}\"><name>Thing {i}</name></item>");
        }
        xml += "</root>";
        assert_eq!(detect(&xml, &facts(), &[]), Some(Kind::MinifiedXml));
        let pretty = xml.replace("><", ">\n<");
        assert_eq!(detect(&pretty, &facts(), &[]), None);
    }

    #[test]
    fn jwt_is_found() {
        let token = "eyJhbGciOiJIUzI1NiIsInR5cCI6IkpXVCJ9.\
                     eyJzdWIiOiIxMjM0NTY3ODkwIiwibmFtZSI6IkpvaG4gRG9lIiwiaWF0IjoxNTE2MjM5MDIyfQ.\
                     SflKxwRJSMeKKF2QT4fwpMeJf36POk6yJV_adQssw5c";
        assert_eq!(detect(token, &facts(), &[]), Some(Kind::Jwt));
        assert!(is_jwt(&format!("Bearer {token}\n")));
        // Three dotted words aren't a token.
        assert!(!is_jwt("www.example.com"));
        // A header without "alg" isn't one either ({"typ":"JWT"}).
        assert!(!is_jwt("eyJ0eXAiOiJKV1QifQ.e30.abc"));
    }

    #[test]
    fn base64_blob_is_found() {
        let text = "Ettin Edit turns text into other text, quickly and safely.\n";
        let b64 = crate::tools::mime::base64_encode(
            text.as_bytes(),
            b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/",
            true,
            Some(76),
        );
        assert_eq!(detect(&b64, &facts(), &[]), Some(Kind::Base64));
        // Base64 of binary data isn't suggested: decoding gives no text.
        let binary: Vec<u8> = (0u8..=255).collect();
        let b64 = crate::tools::mime::base64_encode(
            &binary,
            b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/",
            true,
            None,
        );
        assert!(!is_base64_blob(&b64, b64.len()));
    }

    #[test]
    fn prose_suggests_nothing() {
        let prose = "Ettin Edit is a text editor for Linux and Windows. It is \
                     built for turning text into other text: filtering log files, \
                     converting JSON to YAML, decoding tokens and the like.\n\n\
                     It is not an IDE, and it doesn't try to be one.\n";
        assert_eq!(detect(prose, &facts(), &[]), None);
        // A short word that is valid Base64.
        assert_eq!(detect("test", &facts(), &[]), None);
        assert_eq!(detect("Supercalifragilisticexpi", &facts(), &[]), None);
        assert_eq!(detect("abcdefghijklmnopqrstuvwx", &facts(), &[]), None);
    }

    #[test]
    fn markdown_table_is_not_csv() {
        let table = "| Name | Role |\n|------|------|\n| Ada | admin |\n| Bob | dev |\n";
        assert_eq!(detect(table, &facts(), &[]), None);
        let md = Facts {
            language: "Markdown",
            ..facts()
        };
        assert_eq!(detect("a,b\n1,2\n3,4\n", &md, &[]), None);
    }

    #[test]
    fn csv_is_found() {
        let csv = "name,role,id\nAda,admin,1\nBob,dev,2\nCy,ops,3\n";
        assert_eq!(detect(csv, &facts(), &[]), Some(Kind::Csv));
        let f = Facts {
            language: "CSV",
            ..facts()
        };
        assert_eq!(detect(csv, &f, &[]), Some(Kind::Csv));
    }

    /// The language of a text pasted whole.
    fn pasted(text: &str) -> Option<&'static str> {
        pasted_language(text, text.len())
    }

    #[test]
    fn pasted_prose_and_code_stay_plain_text() {
        for text in [
            "",
            "Just one line of prose, with a comma: and a colon.",
            "Dear Ada,\n\nThank you for the notes.\nSee you on Monday.\n",
            "Paris, France\nRome, Italy\nBerlin, Germany\n",
            "apples,\npears,\nplums,\n",
            "- milk\n- eggs\n- bread\n",
            "From: ada@example.com\nTo: bob@example.com\nSubject: Notes\n",
            "[1]",
            "[see below]",
            "{}",
            "<ada@example.com>",
            "let a = 1;\nlet b = 2;\nlet c = 3;\n",
            "call(a, b);\ncall(c, d);\ncall(e, f);\n",
            "\tone\n\ttwo\n\tthree\n",
            "# A service\nname: web\nports:\n  - 80\n  - 443\n",
            "#!/bin/sh\n# Build it\nmake\n\n# Install it\nmake install\n",
            "/**\n * Runs [it](x).\n * Twice.\n */\n",
            "- handlers[name](event)\n",
        ] {
            assert_eq!(pasted(text), None, "{text:?}");
        }
    }

    #[test]
    fn pasted_json_and_xml_are_found() {
        assert_eq!(pasted("{\"a\": 1}"), Some("JSON"));
        assert_eq!(pasted("\n[1, 2, 3]\n"), Some("JSON"));
        assert_eq!(pasted("{\"a\": 1"), None);
        assert_eq!(pasted("<note><to>Ada</to></note>"), Some("XML"));
        assert_eq!(pasted("<?xml version=\"1.0\"?>\n<a/>\n"), Some("XML"));
        assert_eq!(pasted("<note><to>Ada</note>"), None);
        // HTML can be well-formed too.
        assert_eq!(pasted("<div><p>Hello</p></div>"), None);
        assert_eq!(pasted("<!DOCTYPE html>\n<html></html>"), None);
        // The start of a big text.
        let big = minified_json(200 * 1024);
        assert_eq!(pasted_language(scan_part(&big), big.len()), Some("JSON"));
        let items = "<b>1</b>".repeat(20_000);
        let big = format!("<?xml version=\"1.0\"?><a>{items}</a>");
        assert_eq!(pasted_language(scan_part(&big), big.len()), Some("XML"));
    }

    #[test]
    fn pasted_hl7_is_found() {
        let message = "MSH|^~\\&|APP|FAC|||20260101||ADT^A01|1|P|2.5.1\nPID|1||42||Doe^Jane\n";
        for text in [
            message.to_owned(),
            format!("\u{feff}{message}"),
            format!("\n \t{message}"),
            message.replace('\n', "\r"),
            format!("FHS|^~\\&|APP\n{message}"),
            format!("BHS|^~\\&|APP\n{message}"),
            // The commas would make this CSV.
            "MSH|^~\\&|A,B\nPID|1,2\nPV1|1,2\n".to_owned(),
        ] {
            assert_eq!(pasted(&text), Some("HL7"), "{text:?}");
        }
        for text in [
            "MSH",
            "MSH is the first segment.",
            "The MSH| segment",
            "PID|1||42\n",
            "msh|a",
        ] {
            assert_eq!(pasted(text), None, "{text:?}");
        }
        // The name is the bundled grammar's.
        let names = crate::highlight::tests::shared().language_names();
        assert!(names.iter().any(|n| n == "HL7"));
    }

    #[test]
    fn one_line_json_and_xml_are_formatted() {
        let json = minified_json(4000);
        assert_eq!(minified_language(&json, json.len()), Some("JSON"));
        assert_eq!(minified_language("{\"a\": 1}", 8), None);
        let items = "<item><name>Thing</name></item>".repeat(40);
        let xml = format!("<root>{items}</root>");
        assert_eq!(minified_language(&xml, xml.len()), Some("XML"));
        let html = format!("<div>{items}</div>");
        assert_eq!(minified_language(&html, html.len()), None);
    }

    #[test]
    fn pasted_tables_are_found() {
        let csv = "name,role,id\nAda,admin,1\nBob,dev,2\n";
        assert_eq!(pasted(csv), Some("CSV"));
        assert_eq!(pasted(&csv.replace(',', ";")), Some("CSV"));
        assert_eq!(pasted(&csv.replace(',', "\t")), Some("TSV"));
        assert_eq!(pasted("name,note\nAda,\"one, two\"\nBob,x\n"), Some("CSV"));
        // Two lines could be anything.
        assert_eq!(pasted("a,b\n1,2\n"), None);
        // A big text is cut in the middle of a line.
        let big = csv.repeat(4000);
        assert_eq!(pasted_language(scan_part(&big), big.len()), Some("CSV"));
    }

    #[test]
    fn pasted_markdown_is_found() {
        for text in [
            "# Title\n\nSome text.\n\n## Part\n\nMore text.\n",
            "# Title\n\n- one\n- two\n",
            "## Changes\n- one\n- two\n",
            "Run this:\n\n```sh\n# make\nmake\n```\n",
            "- See [the manual](https://example.com)\n- Try it\n",
            "# Title\n\nSee [the manual](https://example.com).\n",
        ] {
            assert_eq!(pasted(text), Some("Markdown"), "{text:?}");
        }
        assert_eq!(pasted("# Title\n\nSome text.\n"), None);
    }

    #[test]
    fn mixed_line_endings_and_indentation() {
        let f = Facts {
            mixed_line_endings: true,
            ..facts()
        };
        assert_eq!(detect("one\ntwo\n", &f, &[]), Some(Kind::MixedLineEndings));
        let code = "fn a() {\n\tone();\n\ttwo();\n}\nfn b() {\n    three();\n    four();\n}\n";
        assert_eq!(detect(code, &facts(), &[]), Some(Kind::MixedIndentation));
        let tabs = "fn a() {\n\tone();\n\ttwo();\n}\n";
        assert_eq!(detect(tabs, &facts(), &[]), None);
    }

    #[test]
    fn kinds_round_trip_through_their_keys() {
        for k in Kind::ALL {
            assert_eq!(Kind::from_key(k.key()), Some(k));
            let json = serde_json::to_string(&k).unwrap();
            assert_eq!(json, format!("\"{}\"", k.key()));
        }
    }
}

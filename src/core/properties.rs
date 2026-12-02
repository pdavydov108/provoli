//! A document's properties: the PDF's /Info dictionary (title, author,
//! subject, keywords, creator, producer, creation and modification
//! dates) plus basic facts — the page count, the file size, and the
//! first page's size.

use std::collections::HashMap;
use std::path::Path;

use pdf_oxide::object::Object;

use super::open::Document;

/// A document's properties for the properties popup (task 066).
#[derive(Debug, Clone, PartialEq)]
pub struct Properties {
    /// /Title, decoded and trimmed. `None` when the document has no
    /// /Info, the entry is missing or empty, or it is not a decodable
    /// string.
    pub title: Option<String>,
    /// /Author, like `title`.
    pub author: Option<String>,
    /// /Subject, like `title`.
    pub subject: Option<String>,
    /// /Keywords, like `title`.
    pub keywords: Option<String>,
    /// /Creator, like `title`.
    pub creator: Option<String>,
    /// /Producer, like `title`.
    pub producer: Option<String>,
    /// /CreationDate, formatted as `YYYY-MM-DD[ HH:MM:SS][ ±HH:MM]`.
    pub created: Option<String>,
    /// /ModDate, formatted like `created`.
    pub modified: Option<String>,
    /// The number of pages; 0 when the page tree is unreadable.
    pub page_count: usize,
    /// The file size in bytes; `None` without a path or on read error.
    pub file_size: Option<u64>,
    /// The first page's size in points (width, height, after its
    /// /Rotate turn); `None` when the document has no pages.
    pub page_size: Option<(f32, f32)>,
}

/// A document's properties.
///
/// There is no error: every failure degrades per field — a missing or
/// unreadable /Info yields empty optionals, a missing path yields no
/// file size, an unreadable page tree yields 0 pages — so a document
/// without /Info reports cleanly, and the popup always renders.
pub fn document_properties(doc: &Document, path: Option<&Path>) -> Properties {
    let pdf = doc.pdf();
    let info = info_dict(pdf);
    Properties {
        title: info_string(pdf, info.as_ref(), "Title"),
        author: info_string(pdf, info.as_ref(), "Author"),
        subject: info_string(pdf, info.as_ref(), "Subject"),
        keywords: info_string(pdf, info.as_ref(), "Keywords"),
        creator: info_string(pdf, info.as_ref(), "Creator"),
        producer: info_string(pdf, info.as_ref(), "Producer"),
        created: info_date(pdf, info.as_ref(), "CreationDate"),
        modified: info_date(pdf, info.as_ref(), "ModDate"),
        page_count: doc.page_count().unwrap_or_else(|e| {
            tracing::error!(%e, "failed to read the page count");
            0
        }),
        file_size: path.and_then(|path| {
            std::fs::metadata(path)
                .map(|meta| meta.len())
                .inspect_err(|e| {
                    tracing::error!(%e, path = %path.display(), "failed to read the file size");
                })
                .ok()
        }),
        page_size: page_size(pdf),
    }
}

/// The /Info dictionary, resolved: the trailer's /Info (where writers
/// put it), falling back to the catalog's /Info (where some put it).
fn info_dict(pdf: &pdf_oxide::document::PdfDocument) -> Option<HashMap<String, Object>> {
    let from = |dict: &Object| -> Option<HashMap<String, Object>> {
        let info = dict.as_dict()?.get("Info")?;
        let info = pdf.resolve_object(info).ok()?;
        // `as_dict` borrows the resolved object; the dict is owned here,
        // so the clone is a real ownership transfer, not a
        // borrow-checker artifact.
        Some(info.as_dict()?.clone())
    };
    from(pdf.trailer()).or_else(|| {
        pdf.catalog()
            .inspect_err(|e| tracing::error!(%e, "failed to read the catalog"))
            .ok()
            .as_ref()
            .and_then(from)
    })
}

/// A /Info string entry, decoded, trimmed, and `None` when empty.
fn info_string(
    pdf: &pdf_oxide::document::PdfDocument,
    info: Option<&HashMap<String, Object>>,
    key: &str,
) -> Option<String> {
    let raw = info?.get(key)?;
    let value = pdf.resolve_object(raw).ok()?;
    let decoded = decode_pdf_text_string(value.as_string()?);
    let trimmed = decoded.trim();
    (!trimmed.is_empty()).then(|| trimmed.to_string())
}

/// A /Info date entry, formatted (see [`Properties::created`]).
fn info_date(
    pdf: &pdf_oxide::document::PdfDocument,
    info: Option<&HashMap<String, Object>>,
    key: &str,
) -> Option<String> {
    info_string(pdf, info, key).and_then(|raw| parse_pdf_date(&raw))
}

/// The first page's size in points, through the render's box math (the
/// /CropBox∩/MediaBox box, the /Rotate turn) — the same extent the
/// render and the placeholders use.
fn page_size(pdf: &pdf_oxide::document::PdfDocument) -> Option<(f32, f32)> {
    let page = pdf.get_page_info(0).ok()?;
    let rect = super::render::render_box(&page.media_box, page.crop_box.as_ref());
    Some(super::render::rotated_extent(&rect, page.rotation))
}

/// Decode a PDF text string: UTF-16BE/LE when the BOM is present, else
/// PDFDocEncoding (a superset of ISO Latin-1). Mirrors pdf_oxide's
/// private `decode_pdf_text_string` — its public accessors cover only
/// /Producer and /Creator.
fn decode_pdf_text_string(bytes: &[u8]) -> String {
    if bytes.len() >= 2 && bytes[0] == 0xFE && bytes[1] == 0xFF {
        decode_utf16(bytes, true)
    } else if bytes.len() >= 2 && bytes[0] == 0xFF && bytes[1] == 0xFE {
        decode_utf16(bytes, false)
    } else {
        bytes
            .iter()
            .filter_map(|&byte| pdf_oxide::fonts::font_dict::pdfdoc_encoding_lookup(byte))
            .collect()
    }
}

/// Decode a UTF-16 string with a leading BOM: the BOM (2 bytes) is
/// stripped, and a trailing odd byte is dropped. Invalid sequences
/// decode to nothing.
fn decode_utf16(bytes: &[u8], big_endian: bool) -> String {
    let units: Vec<u16> = bytes[2..]
        .chunks(2)
        .filter(|c| c.len() == 2)
        .map(|c| {
            if big_endian {
                u16::from_be_bytes([c[0], c[1]])
            } else {
                u16::from_le_bytes([c[0], c[1]])
            }
        })
        .collect();
    String::from_utf16(&units).unwrap_or_default()
}

/// Parse a PDF date into `YYYY-MM-DD[ HH:MM:SS][ ±HH:MM]`.
///
/// The value is the PDF grammar's `D:YYYYMMDDHHmmSSK` — `K` is `Z`
/// (UTC), `±HH'mm'` (the quotes optional), or a bare `-` (unknown
/// timezone) — with the time optional, the time either the full
/// `HHmmSS` or the `HHmm` shorthand some writers use, and `K` right
/// after the time — or the date, when there is none. `None` when the
/// value is not a PDF date; an unrecognized trailing token is ignored
/// (the popup must always render, and the bare-`-` unknown-timezone
/// form needs the lenient arm).
pub(crate) fn parse_pdf_date(raw: &str) -> Option<String> {
    let s = raw.strip_prefix("D:")?;
    let digits = |from: usize, len: usize| -> Option<u32> {
        let part = s.get(from..from + len)?;
        part.bytes()
            .all(|byte| byte.is_ascii_digit())
            .then(|| part.parse().ok())
            .flatten()
    };

    let year = digits(0, 4)?;
    let month = digits(4, 2)?;
    let day = digits(6, 2)?;
    if !(1..=12).contains(&month) || !(1..=31).contains(&day) {
        return None;
    }
    let mut out = format!("{year:04}-{month:02}-{day:02}");

    // After the date: the optional time — the full `HHmmSS` (six
    // digits) or the `HHmm` shorthand (four) — and `K` right after it.
    // A time starts with a digit; a timezone never does.
    let rest = &s[8..];
    if rest.is_empty() {
        return Some(out);
    }
    let is_digit = |i: usize| rest.as_bytes().get(i).is_some_and(u8::is_ascii_digit);
    if !is_digit(0) {
        // No time: `K` follows the date directly.
        return append_timezone(&mut out, Some(rest)).map(|()| out);
    }
    let (time, end) = if rest.len() >= 6 && (0..6).all(is_digit) {
        let (hour, minute, second) = (digits(8, 2)?, digits(10, 2)?, digits(12, 2)?);
        if hour > 23 || minute > 59 || second > 59 {
            return None;
        }
        (format!(" {hour:02}:{minute:02}:{second:02}"), 14)
    } else if rest.len() >= 4 && (0..4).all(is_digit) {
        let (hour, minute) = (digits(8, 2)?, digits(10, 2)?);
        if hour > 23 || minute > 59 {
            return None;
        }
        (format!(" {hour:02}:{minute:02}:00"), 12)
    } else {
        // A time in neither the full nor the shorthand form.
        return None;
    };
    out.push_str(&time);
    append_timezone(&mut out, s.get(end..)).map(|()| out)
}

/// Append the timezone `K` to `out`: `Z` becomes `+00:00`,
/// `±HH'mm'` (the quotes optional, `mm` defaulting to 0) becomes
/// `±HH:MM`, and a bare `-` — the PDF's "unknown timezone" — leaves
/// the time standing alone.
fn append_timezone(out: &mut String, rest: Option<&str>) -> Option<()> {
    let Some(rest) = rest.filter(|rest| !rest.is_empty()) else {
        return Some(());
    };
    match rest.as_bytes().first()? {
        b'Z' => out.push_str(" +00:00"),
        b'+' | b'-' if rest.len() > 1 => {
            let sign = rest.as_bytes()[0] as char;
            let hours = rest.get(1..3)?.parse::<u32>().ok()?;
            let minutes = rest.get(4..6).and_then(|m| m.parse().ok()).unwrap_or(0);
            if hours > 23 || minutes > 59 {
                return None;
            }
            out.push_str(&format!(" {sign}{hours:02}:{minutes:02}"));
        }
        // A bare `-` (the unknown timezone), or an unrecognized `K`.
        _ => {}
    }
    Some(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::open::open_document;

    fn fixture_path(name: &str) -> std::path::PathBuf {
        crate::core::fixtures_dir().join(name)
    }

    #[test]
    fn document_properties_reads_info() {
        let doc = open_document(&fixture_path("with-info.pdf")).expect("fixture opens");
        let path = fixture_path("with-info.pdf");
        let properties = document_properties(&doc, Some(&path));

        assert_eq!(
            properties.title.as_deref(),
            Some("Provoli Properties Fixture")
        );
        assert_eq!(properties.author.as_deref(), Some("Pablo Test"));
        assert_eq!(
            properties.subject.as_deref(),
            Some("A two-page properties fixture")
        );
        assert_eq!(
            properties.keywords.as_deref(),
            Some("provoli; fixture; pdf")
        );
        assert_eq!(properties.creator.as_deref(), Some("provoli-fixture-gen"));
        assert_eq!(properties.producer.as_deref(), Some("provoli-fixture-gen"));
        assert_eq!(
            properties.created.as_deref(),
            Some("2026-01-02 03:04:05 +02:00")
        );
        assert_eq!(
            properties.modified.as_deref(),
            Some("2026-02-03 04:05:06 -05:30")
        );

        // The basic facts: two 612x792-pt pages, the file's real size.
        assert_eq!(properties.page_count, 2);
        assert_eq!(properties.page_size, Some((612.0, 792.0)));
        assert_eq!(
            properties.file_size,
            Some(std::fs::metadata(&path).expect("fixture exists").len())
        );
    }

    #[test]
    fn properties_without_info() {
        // sample.pdf has no /Info: the metadata degrades to empty
        // optionals, the facts still report.
        let doc = open_document(&fixture_path("sample.pdf")).expect("fixture opens");
        let path = fixture_path("sample.pdf");
        let properties = document_properties(&doc, Some(&path));

        assert_eq!(properties.title, None);
        assert_eq!(properties.author, None);
        assert_eq!(properties.subject, None);
        assert_eq!(properties.keywords, None);
        assert_eq!(properties.creator, None);
        assert_eq!(properties.producer, None);
        assert_eq!(properties.created, None);
        assert_eq!(properties.modified, None);
        assert_eq!(properties.page_count, 2);
        assert_eq!(properties.page_size, Some((612.0, 792.0)));
        assert!(properties.file_size.is_some(), "the file size reports");
    }

    #[test]
    fn properties_without_path_has_no_file_size() {
        let doc = open_document(&fixture_path("sample.pdf")).expect("fixture opens");
        let properties = document_properties(&doc, None);
        assert_eq!(properties.file_size, None);
    }

    #[test]
    fn parse_pdf_date_handles_the_grammar() {
        assert_eq!(
            parse_pdf_date("D:20260102030405+02'00'").as_deref(),
            Some("2026-01-02 03:04:05 +02:00")
        );
        assert_eq!(
            parse_pdf_date("D:20260203040506-05'30'").as_deref(),
            Some("2026-02-03 04:05:06 -05:30")
        );
        assert_eq!(
            parse_pdf_date("D:20260102Z").as_deref(),
            Some("2026-01-02 +00:00")
        );
        assert_eq!(parse_pdf_date("D:20260102").as_deref(), Some("2026-01-02"));
        assert_eq!(
            parse_pdf_date("D:202601020304").as_deref(),
            Some("2026-01-02 03:04:00")
        );
        // The shorthand time may carry the timezone too.
        assert_eq!(
            parse_pdf_date("D:202601020304+02'30'").as_deref(),
            Some("2026-01-02 03:04:00 +02:30")
        );
        assert_eq!(
            parse_pdf_date("D:20260102030405+02").as_deref(),
            Some("2026-01-02 03:04:05 +02:00")
        );
        // A bare `-` is the unknown timezone: the date and time stand
        // alone.
        assert_eq!(
            parse_pdf_date("D:20260102030405-").as_deref(),
            Some("2026-01-02 03:04:05")
        );
    }

    #[test]
    fn parse_pdf_date_rejects_malformed_values() {
        assert_eq!(parse_pdf_date("not a date"), None);
        assert_eq!(parse_pdf_date("D:20261302"), None); // month 13
        assert_eq!(parse_pdf_date("D:20260132"), None); // day 32
        assert_eq!(parse_pdf_date("D:20260102240000"), None); // hour 24
        assert_eq!(parse_pdf_date("D:20260102030499"), None); // second 99
        assert_eq!(parse_pdf_date("20260102030405"), None); // missing the D:
    }
}

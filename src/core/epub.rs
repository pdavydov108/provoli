//! Opening EPUB books: metadata, table of contents, ordered chapters.
//!
//! Parsing goes through rbook (task 178, M25 — `memory/decisions.md`
//! records the choice and the rejected crates); no rbook type leaves
//! this module. A [`Book`] is read eagerly into owned data, so it
//! outlives its archive and carries no lifetime.
//!
//! The chapter prose is extracted from the XHTML with the quick-xml
//! event reader — the same tokenizer rbook uses — because character
//! references (`&nbsp;`, `&#8212;`) arrive as separate events the
//! extraction resolves itself (logged in `memory/decisions.md`).

use std::collections::HashMap;
use std::fmt;
use std::path::Path;

use quick_xml::Reader as XmlReader;
use quick_xml::events::Event;
use rbook::Epub;
use rbook::epub::toc::EpubTocEntry;

/// The media type of a chapter document: only these spine items
/// become chapters.
const XHTML_MEDIA_TYPE: &str = "application/xhtml+xml";

/// A book opened from an `.epub` file: its metadata, table of
/// contents, and the spine's chapters as text, all owned.
#[derive(Debug)]
pub struct Book {
    metadata: Metadata,
    toc: Vec<TocNode>,
    chapters: Vec<Chapter>,
}

impl Book {
    /// The book's descriptive metadata.
    pub fn metadata(&self) -> &Metadata {
        &self.metadata
    }

    /// The table of contents: the nav document's or the NCX's
    /// top-level entries, in book order, each pointing at a chapter.
    pub fn toc(&self) -> &[TocNode] {
        &self.toc
    }

    /// The chapters, in spine (reading) order.
    pub fn chapters(&self) -> &[Chapter] {
        &self.chapters
    }

    /// The display name of `chapter` (an index into [`Book::
    /// chapters`], task 196): the first table-of-contents label
    /// pointing at it, in book order, else the chapter's `<title>`,
    /// else "Chapter {n}" numbered from one by spine index. An empty
    /// label names nothing and is passed over; an out-of-range index
    /// falls to the numbered name.
    pub fn chapter_name(&self, chapter: usize) -> String {
        if let Some(label) = self.toc_label_for(chapter) {
            return label.to_owned();
        }
        if let Some(title) = self.chapters.get(chapter).and_then(Chapter::title) {
            return (*title).to_owned();
        }
        format!("Chapter {}", chapter + 1)
    }

    /// The label of the first TOC entry — depth-first, in book order —
    /// pointing at `chapter` with a non-empty label. `None` when no
    /// entry does.
    fn toc_label_for(&self, chapter: usize) -> Option<&str> {
        fn find(nodes: &[TocNode], chapter: usize) -> Option<&str> {
            nodes.iter().find_map(|node| {
                if node.chapter() == Some(chapter) && !node.label().is_empty() {
                    Some(node.label())
                } else {
                    find(node.children(), chapter)
                }
            })
        }
        find(&self.toc, chapter)
    }
}

/// The book's descriptive metadata — the OPF's dc fields.
#[derive(Debug)]
pub struct Metadata {
    title: String,
    authors: Vec<String>,
    language: Option<String>,
    publisher: Option<String>,
}

impl Metadata {
    /// The title, empty when the book carries none.
    pub fn title(&self) -> &str {
        &self.title
    }

    /// The creators (`dc:creator`), in book order.
    pub fn authors(&self) -> &[String] {
        &self.authors
    }

    /// The primary language, when declared.
    pub fn language(&self) -> Option<&str> {
        self.language.as_deref()
    }

    /// The first publisher, when declared.
    pub fn publisher(&self) -> Option<&str> {
        self.publisher.as_deref()
    }
}

/// One table-of-contents entry: a label, the chapter it points at
/// (when the href resolves into the spine), and its child entries.
#[derive(Debug)]
pub struct TocNode {
    label: String,
    chapter: Option<usize>,
    children: Vec<TocNode>,
}

impl TocNode {
    /// The entry's label as written in the book's table of contents.
    pub fn label(&self) -> &str {
        &self.label
    }

    /// The index into [`Book::chapters`] the entry points at, `None`
    /// when the href leaves the spine (or the entry has no href).
    pub fn chapter(&self) -> Option<usize> {
        self.chapter
    }

    /// The entry's children, nested as the book nests them.
    pub fn children(&self) -> &[TocNode] {
        &self.children
    }
}

/// One chapter: a spine's XHTML document read as text.
#[derive(Debug)]
pub struct Chapter {
    title: Option<String>,
    text: String,
}

impl Chapter {
    /// The document's `<title>`, when it carries a non-empty one.
    pub fn title(&self) -> Option<&str> {
        self.title.as_deref()
    }

    /// The prose: paragraphs separated by newlines, whitespace
    /// collapsed, `style`/`script`/`svg` content dropped.
    pub fn text(&self) -> &str {
        &self.text
    }
}

/// Error opening an EPUB book.
#[derive(Debug)]
pub struct EpubError {
    inner: rbook::ebook::errors::EbookError,
}

impl From<rbook::ebook::errors::EbookError> for EpubError {
    fn from(inner: rbook::ebook::errors::EbookError) -> Self {
        Self { inner }
    }
}

impl fmt::Display for EpubError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "failed to open EPUB: {}", self.inner)
    }
}

impl std::error::Error for EpubError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        Some(&self.inner)
    }
}

/// Opens the EPUB at `path`: metadata, table of contents, and the
/// spine's chapters read as text.
///
/// A non-EPUB file or a corrupt archive fails here with [`EpubError`];
/// nothing panics on book-shaped input.
pub fn open_book(path: &Path) -> Result<Book, EpubError> {
    let epub = Epub::open(path).map_err(EpubError::from)?;
    let metadata = read_metadata(&epub);
    let (chapters, hrefs) = read_chapters(&epub)?;
    let toc = read_toc(&epub, &hrefs);
    Ok(Book {
        metadata,
        toc,
        chapters,
    })
}

/// Reads the dc metadata the book view shows: title, authors,
/// language, publisher. A missing title degrades to empty — books
/// without one still open.
fn read_metadata(epub: &Epub) -> Metadata {
    let meta = epub.metadata();
    Metadata {
        title: meta
            .title()
            .map(|title| title.value().to_string())
            .unwrap_or_default(),
        authors: meta
            .creators()
            .map(|creator| creator.value().to_string())
            .collect(),
        language: meta.language().map(|lang| lang.value().to_string()),
        publisher: meta
            .publishers()
            .next()
            .map(|publisher| publisher.value().to_string()),
    }
}

/// Reads the spine's XHTML documents as chapters, in spine order.
///
/// Non-XHTML spine items (a cover image, say) are skipped. The
/// returned map links each chapter's resolved href to its index, so
/// the table of contents can point at chapters.
fn read_chapters(epub: &Epub) -> Result<(Vec<Chapter>, HashMap<String, usize>), EpubError> {
    let mut chapters = Vec::new();
    let mut hrefs = HashMap::new();
    for source in xhtml_chapters(epub)? {
        let (title, text) = extract_xhtml(source.xhtml());
        hrefs
            .entry(source.href().to_owned())
            .or_insert(chapters.len());
        chapters.push(Chapter { title, text });
    }
    Ok((chapters, hrefs))
}

/// One XHTML document of the spine: its resolved href and its raw
/// markup, in spine order. [`xhtml_chapters`] is the single walk the
/// book view's chapters and the rendered-page pipeline
/// ([`crate::core::pages`]) both use, so the media-type filter has one
/// source.
pub struct SpineSource {
    href: String,
    xhtml: String,
}

impl SpineSource {
    /// The manifest href of the chapter, resolved absolute the way
    /// rbook pre-computes it.
    pub fn href(&self) -> &str {
        &self.href
    }

    /// The chapter's raw XHTML markup.
    pub fn xhtml(&self) -> &str {
        &self.xhtml
    }
}

/// The spine's XHTML documents in spine order, non-XHTML items
/// (a cover image, say) skipped — the walk both the book view's
/// chapters and the rendered-page pipeline start from.
pub fn xhtml_chapters(epub: &Epub) -> Result<Vec<SpineSource>, EpubError> {
    let mut sources = Vec::new();
    for entry in epub.spine().iter() {
        let Some(manifest) = entry.manifest_entry() else {
            continue;
        };
        if manifest.media_type() != XHTML_MEDIA_TYPE {
            continue;
        }
        let xhtml = manifest
            .read_str()
            .map_err(|e| EpubError { inner: e.into() })?;
        sources.push(SpineSource {
            href: manifest.href().path().as_str().to_owned(),
            xhtml,
        });
    }
    Ok(sources)
}

/// Builds the table of contents from the EPUB3 nav document or the
/// legacy NCX — whichever the book carries — mapping each entry's
/// href to a chapter index.
fn read_toc(epub: &Epub, hrefs: &HashMap<String, usize>) -> Vec<TocNode> {
    match epub.toc().contents() {
        Some(root) => root.iter().map(|entry| toc_node(&entry, hrefs)).collect(),
        None => Vec::new(),
    }
}

/// Converts one TOC entry, recursively. Both sides of the href match
/// are resolved absolute paths rbook pre-computed during parsing, so
/// the lookup is plain string equality.
fn toc_node(entry: &EpubTocEntry<'_>, hrefs: &HashMap<String, usize>) -> TocNode {
    let chapter = entry
        .href()
        .and_then(|href| hrefs.get(href.path().as_str()).copied());
    TocNode {
        label: entry.label().to_owned(),
        chapter,
        children: entry.iter().map(|child| toc_node(&child, hrefs)).collect(),
    }
}

// --- XHTML text extraction ---

/// Reads one XHTML document into its `<title>` and prose text: inline
/// elements flow inside a line, every other element's end breaks it,
/// `style`/`script`/`svg` content is dropped, and character references
/// resolve through [`resolve_ref`].
///
/// Malformed markup ends the reading early — the text parsed so far is
/// kept, so a corrupt chapter never fails the book.
fn extract_xhtml(html: &str) -> (Option<String>, String) {
    let mut extractor = Extractor::default();
    let mut reader = XmlReader::from_reader(html.as_bytes());
    loop {
        let event = match reader.read_event() {
            Ok(Event::Eof) => break,
            // Malformed markup: keep what was parsed before the error.
            Err(_) => break,
            Ok(event) => event,
        };
        match event {
            Event::Start(el) => extractor.start(el.local_name().as_ref()),
            Event::Empty(el) => extractor.empty(el.local_name().as_ref()),
            Event::End(el) => extractor.end(el.local_name().as_ref()),
            Event::Text(el) => extractor.text(el.as_ref()),
            Event::CData(el) => extractor.text(el.as_ref()),
            Event::GeneralRef(el) => extractor.reference(&el.into_inner()),
            // Comments, declarations, processing instructions, and
            // doctypes carry no prose.
            _ => {}
        }
    }
    let title = collapse_whitespace(&extractor.title);
    (
        (!title.is_empty()).then_some(title),
        normalize(&extractor.out),
    )
}

/// The extraction state: the prose so far, the title's text, and the
/// nesting counters for the skipped regions (`style`/`script`/`svg`)
/// and the head — whose text is not prose, except the title's.
#[derive(Default)]
struct Extractor {
    out: String,
    title: String,
    skip: usize,
    head: usize,
    in_title: usize,
}

impl Extractor {
    fn start(&mut self, name: &str) {
        match name {
            "head" => self.head += 1,
            "title" => self.in_title += 1,
            _ if is_skipped(name) => self.skip += 1,
            "br" => self.out.push('\n'),
            _ => {}
        }
    }

    fn empty(&mut self, name: &str) {
        if name == "br" || name == "hr" {
            self.out.push('\n');
        }
    }

    fn end(&mut self, name: &str) {
        match name {
            "head" if self.head > 0 => self.head -= 1,
            "title" if self.in_title > 0 => self.in_title -= 1,
            _ if is_skipped(name) => self.skip = self.skip.saturating_sub(1),
            // Every non-inline element's end breaks the line — the
            // default for elements the whitelist doesn't know, too:
            // an unknown element reads as a paragraph gap, the safe
            // direction for text.
            _ if self.skip == 0 && self.head == 0 && !is_inline(name) => self.out.push('\n'),
            _ => {}
        }
    }

    fn text(&mut self, text: &str) {
        if self.skip > 0 {
            return;
        }
        if self.in_title > 0 {
            self.title.push_str(text);
        } else if self.head == 0 {
            self.out.push_str(text);
        }
    }

    fn reference(&mut self, name: &str) {
        if self.skip > 0 {
            return;
        }
        // An unknown name stays verbatim (`&name;`) — corruption stays
        // visible instead of silently dropping text.
        let resolved = resolve_ref(name).unwrap_or_else(|| format!("&{name};"));
        if self.in_title > 0 {
            self.title.push_str(&resolved);
        } else if self.head == 0 {
            self.out.push_str(&resolved);
        }
    }
}

/// Elements whose content is not prose: their text is dropped whole.
fn is_skipped(name: &str) -> bool {
    matches!(name, "style" | "script" | "svg")
}

/// Elements that flow inside a line: the end of any other element
/// breaks it. The whitelist is the prose inlines EPUBs actually use.
fn is_inline(name: &str) -> bool {
    matches!(
        name,
        "a" | "abbr"
            | "b"
            | "bdi"
            | "bdo"
            | "big"
            | "cite"
            | "code"
            | "data"
            | "del"
            | "dfn"
            | "em"
            | "i"
            | "ins"
            | "kbd"
            | "mark"
            | "q"
            | "rb"
            | "rp"
            | "rt"
            | "ruby"
            | "s"
            | "samp"
            | "small"
            | "span"
            | "strong"
            | "sub"
            | "sup"
            | "time"
            | "u"
            | "var"
    )
}

/// The named character references book prose actually uses: the XML
/// predefines, `&nbsp;`, and the typographic set. The zero-width and
/// soft-hyphen marks resolve to nothing — formatting, not text.
const NAMED_REFS: &[(&str, &str)] = &[
    ("amp", "&"),
    ("lt", "<"),
    ("gt", ">"),
    ("quot", "\""),
    ("apos", "'"),
    ("nbsp", "\u{a0}"),
    ("copy", "©"),
    ("reg", "®"),
    ("trade", "™"),
    ("deg", "°"),
    ("plusmn", "±"),
    ("times", "×"),
    ("divide", "÷"),
    ("middot", "·"),
    ("bull", "•"),
    ("hellip", "…"),
    ("mdash", "—"),
    ("ndash", "–"),
    ("lsquo", "\u{2018}"),
    ("rsquo", "\u{2019}"),
    ("ldquo", "\u{201c}"),
    ("rdquo", "\u{201d}"),
    ("laquo", "«"),
    ("raquo", "»"),
    ("lsaquo", "‹"),
    ("rsaquo", "›"),
    ("permil", "‰"),
    ("prime", "′"),
    ("Prime", "″"),
    ("micro", "µ"),
    ("para", "¶"),
    ("sect", "§"),
    ("euro", "€"),
    ("pound", "£"),
    ("yen", "¥"),
    ("cent", "¢"),
    ("dagger", "†"),
    ("Dagger", "‡"),
    ("ordf", "ª"),
    ("ordm", "º"),
    ("sup2", "²"),
    ("sup3", "³"),
    ("frac12", "½"),
    ("frac14", "¼"),
    ("frac34", "¾"),
    ("shy", ""),
    ("zwnj", ""),
    ("zwj", ""),
    ("lrm", ""),
    ("rlm", ""),
];

/// Resolves one character reference's name — without the `&` and `;` —
/// to its replacement. `None` for unknown names and invalid code
/// points; the caller keeps those verbatim.
fn resolve_ref(name: &str) -> Option<String> {
    if let Some(digits) = name.strip_prefix('#') {
        let (radix, digits) = match digits.strip_prefix(['x', 'X']) {
            Some(rest) => (16, rest),
            None => (10, digits),
        };
        let code = u32::from_str_radix(digits, radix).ok()?;
        return char::from_u32(code).map(|ch| ch.to_string());
    }
    NAMED_REFS
        .iter()
        .find(|(known, _)| *known == name)
        .map(|(_, value)| value.to_string())
}

/// The prose with per-line whitespace collapsed (which turns the
/// `&nbsp;` into an ordinary space) and empty lines dropped.
fn normalize(raw: &str) -> String {
    raw.lines()
        .map(collapse_whitespace)
        .filter(|line| !line.is_empty())
        .collect::<Vec<_>>()
        .join("\n")
}

/// One line's whitespace runs — including the non-breaking space —
/// become single spaces, trimmed at both ends.
fn collapse_whitespace(text: &str) -> String {
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}

#[cfg(test)]
mod tests {
    use std::error::Error;
    use std::path::PathBuf;

    use super::*;

    fn fixture(name: &str) -> PathBuf {
        crate::core::fixtures_dir().join(name)
    }

    // --- XHTML text extraction ---

    #[test]
    fn extract_joins_inlines_and_breaks_between_blocks() {
        let html = "<html><body><h1>T</h1><p>a<em>b</em>c</p><p>d</p></body></html>";
        let (title, text) = extract_xhtml(html);
        assert_eq!(title, None);
        assert_eq!(text, "T\nabc\nd");
    }

    #[test]
    fn extract_resolves_character_references() {
        let html = "<p>a&nbsp;b&amp;c&#8212;d&#x2014;e&unknown;</p>";
        let (_, text) = extract_xhtml(html);
        assert_eq!(text, "a b&c—d—e&unknown;");
    }

    #[test]
    fn extract_captures_title_and_skips_style_script_svg() {
        let html = "<html><head><title>  My   Title </title><style>body{}</style></head>\
                    <body><p>text</p><script>var x = 1;</script>\
                    <svg><title>fig</title><text>deco</text></svg></body></html>";
        let (title, text) = extract_xhtml(html);
        assert_eq!(title.as_deref(), Some("My Title"));
        assert_eq!(text, "text");
    }

    #[test]
    fn extract_breaks_on_br_and_hr() {
        let html = "<p>one<br/>two<hr/><p>three";
        let (_, text) = extract_xhtml(html);
        assert_eq!(text, "one\ntwo\nthree");
    }

    #[test]
    fn extract_keeps_text_parsed_before_malformed_markup() {
        let html = "<p>before</p><";
        let (_, text) = extract_xhtml(html);
        assert_eq!(text, "before");
    }

    // --- the fixture books ---

    #[test]
    fn open_book_reads_metadata() {
        let book = open_book(&fixture("book.epub")).expect("fixture opens");
        let meta = book.metadata();
        assert_eq!(meta.title(), "My Little Book");
        assert_eq!(meta.authors(), ["Jane Doe"]);
        assert_eq!(meta.language(), Some("en"));
        assert_eq!(meta.publisher(), None);
    }

    #[test]
    fn open_book_reads_chapters_in_spine_order_with_text() {
        let book = open_book(&fixture("book.epub")).expect("fixture opens");
        let chapters = book.chapters();
        assert_eq!(chapters.len(), 2);
        assert_eq!(chapters[0].title(), Some("Chapter 1"));
        assert_eq!(
            chapters[0].text(),
            "Chapter 1\nIt was a dark and stormy night.\n\
             The second paragraph of the book & then some — really."
        );
        assert_eq!(chapters[1].title(), Some("Chapter 2"));
        assert_eq!(chapters[1].text(), "Chapter 2\nThe story continues here.");
    }

    #[test]
    fn open_book_skips_non_xhtml_spine_items() {
        // book.epub's spine references its cover image ahead of both
        // chapters: the media-type filter must drop it, leaving exactly
        // the two XHTML chapters — and the TOC's indices must still
        // point at them.
        let book = open_book(&fixture("book.epub")).expect("fixture opens");
        let chapters = book.chapters();
        assert_eq!(chapters.len(), 2);
        assert_eq!(chapters[0].title(), Some("Chapter 1"));
        assert_eq!(chapters[1].title(), Some("Chapter 2"));
        let toc = book.toc();
        assert_eq!(toc[0].chapter(), Some(0));
        assert_eq!(toc[1].chapter(), Some(1));
    }

    #[test]
    fn open_book_reads_toc_from_the_nav_document() {
        let book = open_book(&fixture("book.epub")).expect("fixture opens");
        let toc = book.toc();
        assert_eq!(toc.len(), 2);
        assert_eq!(toc[0].label(), "Chapter 1");
        assert_eq!(toc[0].chapter(), Some(0));
        assert_eq!(toc[1].label(), "Chapter 2");
        assert_eq!(toc[1].chapter(), Some(1));
        assert!(toc[0].children().is_empty());
    }

    #[test]
    fn open_book_reads_toc_from_ncx_when_no_nav_document() {
        let book = open_book(&fixture("book-ncx.epub")).expect("fixture opens");
        let toc = book.toc();
        assert_eq!(toc.len(), 2);
        assert_eq!(toc[0].label(), "Chapter 1");
        assert_eq!(toc[0].chapter(), Some(0));
        assert_eq!(toc[1].label(), "Chapter 2");
        assert_eq!(toc[1].chapter(), Some(1));
        assert!(
            book.chapters()[0]
                .text()
                .contains("It was a dark and stormy night.")
        );
    }

    #[test]
    fn chapter_name_is_the_toc_label_pointing_at_the_chapter() {
        // Task 196: the fixture's TOC labels name its chapters — the
        // display name is the first label pointing at the chapter.
        let book = open_book(&fixture("book.epub")).expect("fixture opens");
        assert_eq!(book.chapter_name(0), "Chapter 1");
        assert_eq!(book.chapter_name(1), "Chapter 2");
    }

    #[test]
    fn chapter_name_falls_back_to_the_title_then_the_spine_number() {
        // Task 196's chain, built directly — the fixtures do not
        // carry a chapter the TOC skips or one without a `<title>`:
        // the label wins where it points (even nested, in book
        // order), an empty label names nothing, then the chapter's
        // `<title>`, then "Chapter {n}" by 1-based spine index —
        // out of range included.
        let book = Book {
            metadata: Metadata {
                title: String::new(),
                authors: Vec::new(),
                language: None,
                publisher: None,
            },
            toc: vec![TocNode {
                label: "Part One".to_string(),
                chapter: None,
                children: vec![
                    TocNode {
                        label: String::new(),
                        chapter: Some(0),
                        children: Vec::new(),
                    },
                    TocNode {
                        label: "Inner".to_string(),
                        chapter: Some(0),
                        children: Vec::new(),
                    },
                ],
            }],
            chapters: vec![
                Chapter {
                    title: Some("The Title".to_string()),
                    text: String::new(),
                },
                Chapter {
                    title: None,
                    text: String::new(),
                },
                Chapter {
                    title: Some("Another Title".to_string()),
                    text: String::new(),
                },
            ],
        };
        // The empty label points at chapter 0 but names nothing: the
        // nested "Inner" does — over the chapter's own `<title>`.
        assert_eq!(book.chapter_name(0), "Inner");
        // Chapter 1: no TOC entry points at it and no `<title>` —
        // the spine number names it; chapter 2 has a `<title>` and
        // no TOC entry — the title names it.
        assert_eq!(book.chapter_name(1), "Chapter 2");
        assert_eq!(book.chapter_name(2), "Another Title");
        // Out of range falls to the numbered name.
        assert_eq!(book.chapter_name(9), "Chapter 10");
    }

    #[test]
    fn open_book_rejects_a_non_epub_file() {
        let path =
            std::env::temp_dir().join(format!("provoli-not-epub-{}.epub", std::process::id()));
        std::fs::write(&path, b"not an epub at all").expect("writes");
        let error = open_book(&path).expect_err("non-EPUB errors");
        let _ = std::fs::remove_file(&path);
        // The OpenError family shape: the source is the wrapped rbook error.
        let source = error.source().expect("source is set");
        assert!(
            source
                .downcast_ref::<rbook::ebook::errors::EbookError>()
                .is_some(),
            "source is the wrapped rbook error"
        );
        assert!(error.to_string().contains("failed to open EPUB"));
    }

    #[test]
    fn open_book_rejects_a_truncated_archive() {
        let bytes = std::fs::read(fixture("book.epub")).expect("fixture reads");
        let path =
            std::env::temp_dir().join(format!("provoli-truncated-{}.epub", std::process::id()));
        std::fs::write(&path, &bytes[..bytes.len() / 2]).expect("writes");
        let result = open_book(&path);
        let _ = std::fs::remove_file(&path);
        assert!(result.is_err());
    }

    #[test]
    fn open_book_missing_file_errors() {
        let error = open_book(Path::new("/nonexistent/provoli-missing.epub"))
            .expect_err("missing file errors");
        assert!(error.source().is_some());
    }
}

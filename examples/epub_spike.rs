//! Task 180 spike: EPUB chapters in, RGBA page images out, via blitz.
//!
//! Renders every XHTML spine item of every EPUB in a corpus directory to
//! fixed-height pages — the pagination a book viewer would show — through
//! `blitz-html` (parse) → `blitz-dom` (style + layout) → `blitz-paint` →
//! `anyrender_vello_cpu` (CPU rasterization), timing each phase per page.
//! `--pdf` adds pdf_oxide/tiny-skia page renders of one PDF at the same
//! effective dpi to the same table. PNGs land in `--out` for the fidelity
//! check (page 0 of each chapter by default, every page with `--pngs all`).
//!
//! One "page" is one `page-height`-tall slice of a chapter: the document is
//! laid out once, then each page is painted by scrolling the viewport to the
//! slice and rasterizing that viewport-sized buffer — the same one-shot
//! rasterize-to-RGBA shape provoli's PDF pipeline uses.
//!
//! The resource provider and the spine walk live in core (task 184):
//! this example imports `ZipNet` and `xhtml_chapters` from there and
//! keeps the benchmark harness — it is the blitz API smoke test, not a
//! second pipeline.
//!
//! ```text
//! cargo run --release --example epub_spike -- <corpus-dir> [options]
//!
//!   --out DIR            PNG output directory (default: <corpus>/spike-out)
//!   --width CSS-PX       page width in CSS px (default 800)
//!   --page-height CSS-PX page height in CSS px (default 1131, A4-like)
//!   --scale F            device scale factor (default 2.0 → 192 dpi)
//!   --pdf-scale F        PDF render scale (default 2.67 → 192 dpi, matching)
//!   --pdf FILE           also benchmark this PDF, page by page
//!   --filter SUBSTR      only books whose file name contains SUBSTR
//!   --pngs all           write every page's PNG, not just the first
//! ```

use std::{
    env, fs,
    path::{Path, PathBuf},
    process,
    sync::Arc,
    time::{Duration, Instant},
};

use anyrender::{AntiAliasing, PaintScene as _, render_to_buffer};
use anyrender_vello_cpu::VelloCpuImageRenderer;
use blitz_dom::{DocumentConfig, Point, util::Color};
use blitz_html::HtmlDocument;
use blitz_paint::paint_scene;
use blitz_traits::net::NetProvider;
use blitz_traits::shell::{ColorScheme, Viewport};
use peniko::{
    Fill,
    kurbo::{Affine, Rect},
};
use rbook::Epub;

use provoli::core::{
    epub::xhtml_chapters,
    open::open_document,
    pages::{BASE_URL, RESOLVE_CAP, ZipNet},
    render::render_page,
};

fn main() {
    if let Err(err) = run() {
        eprintln!("epub spike failed: {err}");
        process::exit(1);
    }
}

fn run() -> Result<(), Box<dyn std::error::Error>> {
    let args = Args::parse()?;
    fs::create_dir_all(&args.out)?;

    let mut books: Vec<PathBuf> = fs::read_dir(&args.corpus)?
        .filter_map(|entry| entry.ok().map(|entry| entry.path()))
        .filter(|path| {
            path.extension()
                .is_some_and(|ext| ext.eq_ignore_ascii_case("epub"))
        })
        .filter(|path| {
            args.filter.as_ref().is_none_or(|needle| {
                path.file_stem()
                    .is_some_and(|stem| stem.to_string_lossy().contains(needle))
            })
        })
        .collect();
    books.sort();

    println!(
        "blitz page {}x{} CSS px @ scale {} ({} dpi); pages of {} CSS px",
        args.width,
        args.page_height,
        args.scale,
        (96.0 * args.scale as f64) as u32,
        args.page_height
    );
    print_epub_header();
    for book in &books {
        render_book(book, &args)?;
    }
    if let Some(pdf) = &args.pdf {
        println!();
        print_pdf_header();
        render_pdf(pdf, &args)?;
    }
    Ok(())
}

// --- command line ---

struct Args {
    corpus: PathBuf,
    out: PathBuf,
    width: u32,
    page_height: u32,
    scale: f32,
    pdf_scale: f32,
    pngs_all: bool,
    filter: Option<String>,
    pdf: Option<PathBuf>,
}

impl Args {
    fn parse() -> Result<Self, String> {
        let mut args = Args {
            corpus: PathBuf::new(),
            out: PathBuf::new(),
            width: 800,
            page_height: 1131,
            scale: 2.0,
            pdf_scale: 2.67,
            pngs_all: false,
            filter: None,
            pdf: None,
        };
        let mut it = env::args().skip(1);
        while let Some(arg) = it.next() {
            match arg.as_str() {
                "--out" => args.out = PathBuf::from(next_value(&mut it, "--out")?),
                "--width" => args.width = num("--width", &mut it)?,
                "--page-height" => args.page_height = num("--page-height", &mut it)?,
                "--scale" => {
                    args.scale = next_value(&mut it, "--scale")?
                        .parse()
                        .map_err(|_| bad("--scale"))?
                }
                "--pdf-scale" => {
                    args.pdf_scale = next_value(&mut it, "--pdf-scale")?
                        .parse()
                        .map_err(|_| bad("--pdf-scale"))?
                }
                "--pdf" => args.pdf = Some(PathBuf::from(next_value(&mut it, "--pdf")?)),
                "--filter" => args.filter = Some(next_value(&mut it, "--filter")?),
                "--pngs" => {
                    let mode = next_value(&mut it, "--pngs")?;
                    if mode != "all" {
                        return Err(format!("--pngs takes 'all', got '{mode}'"));
                    }
                    args.pngs_all = true;
                }
                other if other.starts_with('-') => return Err(format!("unknown flag {other}")),
                _ if args.corpus.as_os_str().is_empty() => args.corpus = PathBuf::from(arg),
                _ => return Err(format!("unexpected argument {arg}")),
            }
        }
        if args.corpus.as_os_str().is_empty() {
            return Err(
                "usage: epub_spike <corpus-dir> [--out DIR] [--pdf FILE] [--filter SUB] [--pngs all]"
                    .to_string(),
            );
        }
        if args.out.as_os_str().is_empty() {
            args.out = args.corpus.join("spike-out");
        }
        Ok(args)
    }
}

fn next_value(it: &mut impl Iterator<Item = String>, flag: &str) -> Result<String, String> {
    it.next().ok_or_else(|| format!("{flag} needs a value"))
}

fn num(flag: &str, it: &mut impl Iterator<Item = String>) -> Result<u32, String> {
    next_value(it, flag)?.parse().map_err(|_| bad(flag))
}

fn bad(arg: &str) -> String {
    format!("{arg} needs a number")
}

// --- one chapter, rendered to pages ---

/// Timings and geometry of one rendered chapter.
struct ChapterResult {
    pages: usize,
    width: u32,
    height: u32,
    parse: Duration,
    resolve: Duration,
    raster: Duration,
    slowest_page: Duration,
}

/// Parses `xhtml`, resolves style+layout once, then rasterizes the chapter
/// page by page: each page scrolls the viewport to its slice and paints the
/// viewport-sized buffer. PNGs are written as pages render (first page
/// only, unless `--pngs all`), named `<stem>-<page>.png`.
fn render_chapter(
    net: &Arc<ZipNet>,
    xhtml: &str,
    href: &str,
    args: &Args,
    stem: &str,
) -> Result<ChapterResult, Box<dyn std::error::Error>> {
    let page_w = (args.width as f32 * args.scale) as u32;
    let page_h = (args.page_height as f32 * args.scale) as u32;

    let parse_start = Instant::now();
    let cloned: Arc<ZipNet> = Arc::clone(net);
    let net_provider: Arc<dyn NetProvider> = cloned;
    let mut doc = HtmlDocument::from_xml(
        xhtml,
        DocumentConfig {
            base_url: Some(format!("{BASE_URL}/{href}")),
            net_provider: Some(net_provider),
            viewport: Some(Viewport::new(
                page_w,
                page_h,
                args.scale,
                ColorScheme::Light,
            )),
            ..Default::default()
        },
    );
    let parse = parse_start.elapsed();

    let resolve_start = Instant::now();
    // One resolve ingests the previous wave of fetches and may trigger the
    // next; stop once nothing new arrives and nothing critical is pending.
    let mut seen_fetches = usize::MAX;
    for _ in 0..RESOLVE_CAP {
        doc.resolve_at_time_origin();
        let fetches = net.stats().0;
        if fetches == seen_fetches && !doc.has_pending_critical_resources() {
            break;
        }
        seen_fetches = fetches;
    }
    let resolve = resolve_start.elapsed();

    let content_height = doc.root_element().final_layout().size.height;
    let pages = ((content_height / args.page_height as f32).ceil() as usize).max(1);

    let mut raster = Duration::ZERO;
    let mut slowest_page = Duration::ZERO;
    for page in 0..pages {
        doc.set_viewport_scroll(Point {
            x: 0.0,
            y: page as f64 * args.page_height as f64,
        });
        let page_start = Instant::now();
        let buffer = render_to_buffer::<VelloCpuImageRenderer, _>(
            |scene| {
                scene.fill(
                    Fill::NonZero,
                    Affine::IDENTITY,
                    Color::WHITE,
                    None,
                    &Rect::new(0.0, 0.0, page_w as f64, page_h as f64),
                    AntiAliasing::Enabled,
                );
                paint_scene(scene, &mut doc, args.scale as f64, page_w, page_h, 0, 0);
            },
            page_w,
            page_h,
        );
        let dt = page_start.elapsed();
        raster += dt;
        slowest_page = slowest_page.max(dt);

        let write = args.pngs_all || page == 0;
        if write {
            let name = format!("{stem}-{page:02}.png");
            image::save_buffer(
                args.out.join(name),
                &buffer,
                page_w,
                page_h,
                image::ExtendedColorType::Rgba8,
            )?;
        }
    }

    Ok(ChapterResult {
        pages,
        width: page_w,
        height: page_h,
        parse,
        resolve,
        raster,
        slowest_page,
    })
}

// --- one book: every XHTML spine item, in spine order ---

fn render_book(path: &Path, args: &Args) -> Result<(), Box<dyn std::error::Error>> {
    let epub = Epub::open(path)?;
    let chapters = xhtml_chapters(&epub)?;
    let net = Arc::new(ZipNet::new(epub));
    let stem = path
        .file_stem()
        .map(|stem| stem.to_string_lossy().to_string())
        .unwrap_or_else(|| "book".to_string());

    let mut totals = Totals::default();
    for (index, source) in chapters.iter().enumerate() {
        let chapter_stem = format!("{stem}-{index:02}");
        match render_chapter(&net, source.xhtml(), source.href(), args, &chapter_stem) {
            Ok(result) => {
                totals.absorb(&result);
                print_epub_row(&stem, index, &result);
            }
            Err(err) => println!("  {stem} ch {index:02}: FAILED: {err}"),
        }
    }

    let (fetches, hits, misses) = net.stats();
    println!(
        "  {stem}: {} chapters, {} pages, raster {:?} (slowest page {:?}), \
         resolve {:?}, parse {:?}; resources {}/{} served ({} missed)",
        chapters.len(),
        totals.pages,
        totals.raster,
        totals.slowest_page,
        totals.resolve,
        totals.parse,
        hits,
        fetches,
        misses,
    );
    for miss in net.sample_misses() {
        println!("    missed: {miss}");
    }
    Ok(())
}

#[derive(Default)]
struct Totals {
    pages: usize,
    parse: Duration,
    resolve: Duration,
    raster: Duration,
    slowest_page: Duration,
}

impl Totals {
    fn absorb(&mut self, result: &ChapterResult) {
        self.pages += result.pages;
        self.parse += result.parse;
        self.resolve += result.resolve;
        self.raster += result.raster;
        self.slowest_page = self.slowest_page.max(result.slowest_page);
    }
}

// --- the PDF side: pdf_oxide + tiny-skia, page by page ---

fn render_pdf(path: &Path, args: &Args) -> Result<(), Box<dyn std::error::Error>> {
    let doc = open_document(path)?;
    let pages = doc.page_count()?;
    let stem = path
        .file_stem()
        .map(|stem| stem.to_string_lossy().to_string())
        .unwrap_or_else(|| "pdf".to_string());

    let mut raster = Duration::ZERO;
    for page in 0..pages {
        let start = Instant::now();
        let image = render_page(&doc, page, args.pdf_scale)?;
        let dt = start.elapsed();
        raster += dt;
        let mpx = (image.width as f64 * image.height as f64) / 1e6;
        println!(
            "{:<28} {:>3} {:>5} {:>5} {:>11} {:>9} {:>8.1}",
            stem,
            page,
            1,
            0,
            format!("{}x{}", image.width, image.height),
            ms(dt),
            ms(dt) / mpx,
        );
    }
    println!("  {stem}: {pages} pages, raster {raster:?}");
    Ok(())
}

// --- table output ---

fn print_epub_header() {
    println!(
        "{:<28} {:>3} {:>5} {:>5} {:>11} {:>8} {:>9} {:>9} {:>9} {:>8}",
        "book", "ch", "pgs", "err", "size", "parse", "resolve", "raster", "raster/pg", "ms/Mpx"
    );
}

fn print_pdf_header() {
    println!(
        "{:<28} {:>3} {:>5} {:>5} {:>11} {:>9} {:>8}",
        "pdf", "pg", "pgs", "err", "size", "raster", "ms/Mpx"
    );
}

fn print_epub_row(stem: &str, index: usize, result: &ChapterResult) {
    let mpx = (result.width as f64 * result.height as f64 * result.pages as f64) / 1e6;
    println!(
        "{:<28} {:>3} {:>5} {:>5} {:>11} {:>8} {:>9} {:>9} {:>9} {:>8}",
        stem,
        index,
        result.pages,
        "-",
        format!("{}x{}", result.width, result.height),
        ms(result.parse),
        ms(result.resolve),
        ms(result.raster),
        ms(result.raster / result.pages as u32),
        ms(result.raster) / mpx,
    );
}

fn ms(duration: Duration) -> f64 {
    duration.as_secs_f64() * 1e3
}

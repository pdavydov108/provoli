# EPUB fixture sources

The sources of the EPUB fixtures in the parent directory
(`tests/fixtures/`), kept here so the fixtures stay rebuildable —
an `.epub` is a zip, and the binaries alone say nothing.

- `epub3/` → `book.epub` — an EPUB 3 package: the table of contents
  is a `nav.xhtml` document (`properties="nav"`).
- `epub2-ncx/` → `book-ncx.epub` — the same book as an EPUB 2
  package: no nav document, the TOC is a legacy `toc.ncx`
  (`<spine toc="ncx">`).
- `epub3-long-toc/` → `long-toc.epub` — a one-chapter EPUB 3 whose
  long TOC label is far wider than the left pane: the fixture for
  task 189's single-line chapter rows and hover tooltip. The other two
  books' TOCs are pinned entry-for-entry by the core's tests, so the
  long label lives here instead.
- `epub3-three/` → `book3.epub` — a three-chapter EPUB 3, one short
  chapter each, no cover: the fixture for task 197's two-way book
  run, whose head growth and backward re-origins need a chapter above
  the run's first.
- `epub3-blocks/` → `blocks.epub` — a one-chapter EPUB 3 of fixed-height
  blocks, a 400px-tall image and fixed gaps (the CSS comments record
  the offsets): the fixture for task 187's block-aligned page breaks —
  tall enough to slice, with the image straddling the first page's cut
  under the old slice math.

Both chapters carry character references (`&nbsp;`, `&amp;`,
`&#8212;`) so the text extraction's entity handling is exercised
end to end.

`book.epub` additionally references its cover image (`images/cover.png`)
from the spine, ahead of both chapters, so the media-type filter that
skips non-XHTML spine items is exercised end to end — the book still
yields exactly two chapters and the TOC indices still line up.

## Rebuilding

From this directory, with the `zip` CLI (the EPUB spec requires the
`mimetype` entry first and *stored*, never deflated — hence the
`-0`):

```sh
cd epub3
rm -f ../../book.epub
zip -q -X -0 ../../book.epub mimetype
zip -q -r -X ../../book.epub META-INF OEBPS

cd ../epub2-ncx
rm -f ../../book-ncx.epub
zip -q -X -0 ../../book-ncx.epub mimetype
zip -q -r -X ../../book-ncx.epub META-INF OEBPS

cd ../epub3-long-toc
rm -f ../../long-toc.epub
zip -q -X -0 ../../long-toc.epub mimetype
zip -q -r -X ../../long-toc.epub META-INF OEBPS

cd ../epub3-blocks
rm -f ../../blocks.epub
zip -q -X -0 ../../blocks.epub mimetype
zip -q -r -X ../../blocks.epub META-INF OEBPS
```

`zip` updates an existing archive instead of replacing it — that is
why each build removes the old one first.
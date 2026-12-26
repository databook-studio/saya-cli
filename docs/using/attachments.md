# Attaching a document

Name a document in the folder with `@report.pdf`, or attach one in an editor or
app that speaks the [agent protocol](../capabilities/editors.md#documents). SAYA
reads its text and gives it to the model as data from a file, not as
instructions. These are read:

| Kind | Names that end in |
| --- | --- |
| PDF | `.pdf` |
| Word | `.docx`, `.docm`, `.dotx` |
| Excel | `.xlsx`, `.xlsm`, `.xltx` |
| PowerPoint | `.pptx`, `.pptm`, `.ppsx`, `.potx` |

SAYA can also [make a new Word, Excel or PowerPoint file](documents.md).

## What a page is

A PDF has pages. The other files do not say where their pages end, so they are
given in pieces with another name, and every count and note uses it:

- **PowerPoint: a slide**, in the order they are shown. Hidden ones are counted
  and marked.
- **Word: a part**, about a page of text, cut between paragraphs. Part 4 is not
  page 4 of the printed document.
- **Excel: a part**, some rows of one sheet. Its first line names the sheet and
  the rows it holds.

- **The first pages go with the message**: up to 32 KiB of text for one
  document, 64 KiB for all of a message. SAYA says which pages those were.
- **The rest can be read later.** While the chat is open, the model has one more
  tool, `read_attachment`, that gives it further pages, 16 KiB at a time. A
  `[tools] allow` list must name it.
- **Nothing of a document is written to disk.** Its text is held in memory for
  the chat. The saved chat keeps one line with its name and number of pages, so
  a resumed chat knows what was attached and the text has to be attached again.
  What the model quotes in an answer is part of the answer, and is saved with it.

## Limits

- 10 MiB and 300 pages, slides or parts a document; 2 MiB of text; 10 seconds to read.
- Four documents a message. A chat holds eight: the oldest makes room, and SAYA
  says so.
- A document named with `@` must be within the 8 MiB limit for reading a file in
  the folder, and shares the message's 64 KiB with the other files it names.

- A workbook with more than 2 MiB of text is read as far as there is room, the
  small sheets whole, and SAYA says which rows of a long one were not read.
- An Office file may be made of 20,000 parts and unpack to 256 MiB.

## How Office files are read

- **Word:** headings, lists with their numbers, tables, links with their address,
  notes and comments below the paragraph they belong to, and what stands above
  and below the pages. Tracked changes are read as if all were accepted, and
  SAYA says that there are some. Hidden text is marked `[hidden: ...]`.
- **Excel:** every sheet by name, hidden ones marked, each cell with its address.
  A formula is given with the result the file holds; nothing is worked out
  again. Dates are written `2026-03-04`, amounts and percentages as the sheet
  shows them, with the saved number beside a rounded one. Hidden rows and
  columns, merged cells, names, links and comments are told.
- **PowerPoint:** each slide with its title, points, tables, notes and comments,
  and words of its background once.

Macros are never run or read. SAYA names them and says so.

## What SAYA tells you

SAYA says what it could not read, to you and to the model, with the page:

- letters the file does not name, for instance `page 4: 12 letters could not be
  read`; each stands as `�` in the text;
- pages that are pictures of text; there is no character recognition;
- a damaged or missing part: a page, a font, a form field, the file's own index;
- a form in a format the pages do not show, and files packed inside;
- in a PDF, pages with right-to-left text, where the order may be wrong: one
  sentence for all of them. A single foreign word on a page does not count.
  Office files hold such text in the order it is read;
- in an Office file: pictures (with their description, where they have one),
  charts, hand drawings, sounds and films, equations given without their layout,
  formulas without a saved result, other files that formulas name, macros,
  ready-made pieces a template keeps, and any part of a kind that is not read.

## What is refused

- A password-protected document. One that only restricts copying or printing
  opens with no password and is read.
- A document where every page is a picture, or with no text at all.
- A document where more than one letter in five cannot be read.
- A file that unpacks to far more than its size, or is made of too many parts.
- The older Office files `.doc`, `.xls` and `.ppt`, and `.xlsb`. Save the document
  as `.docx`, `.xlsx` or `.pptx` first.
- An Office file that lists one of its parts twice, or packs two in the same
  bytes: programs would read it in different ways.
- A file too damaged to open.

## What can be missing without a word

Some losses cannot be told from the file itself. Check the document when a
detail matters.

- **Wrong letters the file itself names.** If a file says a glyph is an `m` and
  draws an `n`, SAYA reads `m`. Only impossible pairs of Arabic letters are
  noticed.
- **Arabic, Persian or Urdu letters that share a shape.** Some files name the
  Arabic yeh and heh by a Persian or Urdu letter. SAYA gives the Arabic letter
  when the other letters of the page, or of the document, show that the text is
  Arabic. In any other text, and where too few letters tell, it gives what the
  file says. In a Persian text heh becomes the plain one.
- **Damage in parts without a checksum.** Most files compress their text, and a
  damaged part shows. In an uncompressed file, or one written without checksums,
  a changed letter or number looks like any other. A damaged measure can join
  words or split them, with every letter still there.
- **Text inside pictures** on a page that also has text of its own: stamps,
  charts, screenshots, handwriting.
- **Remarks added over a page** (sticky notes and their replies), and the
  document's title, bookmarks and links.
- **Text you cannot see on the page** but that the file holds, such as white or
  hidden text, is read like any other and is not marked.

In Office files, these are not told:

- **How it looks:** colours, fonts, animations, and what a colour stands for.
- **Rules behind the cells:** lists of allowed values, conditional formats, filters
  and the settings of a pivot table. Its result is in the cells.
- **What a program adds as it draws:** page numbers, dates and other fields without
  a saved text, and the lines above and below a printed sheet.
- **Old results.** A formula's saved result can be out of date when another
  program changed the file without working it out.
- **A Word page.** Page numbers, columns and where a page ends are not in the file.
- **The document's own data:** its author, title and history.

## What may come out badly

- Where a cell of a table spans columns, the cells it covers are empty.
- Shapes on a slide are read from the back to the front, which can differ from
  how a person reads them.
- In a PDF, text is put in order from where it sits on the page and the order it was drawn
  in. Pages of one or two columns read in order; three or more may not.
- Tables with long cells can come out column by column.
- Vertical text, and scripts written from right to left, are read; mixed lines
  can come out in another order.
- With right-to-left text the order of words, numbers and cells may be wrong, and
  SAYA always says so: narrow gaps between number cells, web addresses, lines
  drawn in pieces and Urdu in a slanted (Nastaliq) typeface are known cases.
- A heading over several columns of a table can come out late, with the column
  under it.

## How it is read

A separate process of the same program reads the file, with no environment and
with time, memory and output limits. It is ended when it passes one. On macOS
and Linux it cannot open files or network connections or start a program; on
Windows it cannot start a program, is held to its memory limit and ends with its
parent, and nothing stops it opening a file or a connection.

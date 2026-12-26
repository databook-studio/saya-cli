# Making a Word, Excel or PowerPoint file

Ask for one in your own words: *write our terms as a Word document*, *put the
costs in Excel*, *turn my notes into ten slides*. The model writes the content
as plain text and SAYA makes the file from it, on your computer, with no other
program.

It is written the way any file is: in the folder of the chat, with the same
permission, and `/rewind` takes it back. The approval shows the whole content as
text before anything is written.

## What the file can hold

- **Word (`.docx`):** headings, paragraphs, bold, italic, struck-out and code text,
  links, numbered and plain lists, quotes, tables and pieces of code, in Word's
  own styles.
- **PowerPoint (`.pptx`):** a slide for each `#` or `##` heading, with points, text
  and tables; what follows `Notes:` is what you say with the slide. A slide that
  holds more than fits goes on to another of the same title.
- **Excel (`.xlsx`):** a sheet for each `# name`, and a row for each line of a
  table. The first line of a table is row 1 of its sheet and names the columns.

In a sheet, a cell becomes a number, an amount of money, a percentage or a date
(`2026-03-04`) only where the sheet then shows exactly what was written: `007` and
a long card number stay text. A `'` before a cell keeps it text.

**A cell that starts with `=` is text** unless the model asks for formulas, and
the approval then says so in its first line. SAYA works out simple ones itself
(`+ - * / ^ %`, comparisons, `SUM`, `AVERAGE`, `MIN`, `MAX`, `COUNT`, `COUNTA`, `ROUND`
and `IF`), so that a preview or a phone shows their results. It gives no result it
is not sure of: the other cells get theirs when a spreadsheet program opens the
file, and SAYA names them. A result is shown as the cells it rests on are: a sum of
money as money, a day and 30 as a day. The model can state another format behind
a formula, `=A1/B1 {0.0%}`; where neither says anything, two decimals are shown
and the whole number is kept. A formula that reaches out of the workbook,
to a web address, another file or another program, is refused.

## What it does not do

- **It does not change a file that exists**, and never replaces one. Ask for a new
  name.
- Pictures, charts, colours and page layouts are not put in. A picture in the
  content is left out with its words and name in its place, and SAYA says so.
- A link leads to the web or to a mail address. Any other address is written as
  text.

## The tool

The model has one tool for this, `create_document`, with the path, the content and
`formulas`. It is in the request only once a message of yours asks for such a
file, or a Word, Excel or PowerPoint file is attached; other requests are
unchanged. A `[tools] allow` list must name it, and naming it offers it always.

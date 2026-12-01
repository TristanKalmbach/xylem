# Sample publication

A publication made of several document types, the way many publishing
systems split one: a cover, front matter and the body, each with its own
schema and editing styles. Every part's document element is `<module>`, and
the documents do not name their schema, so Xylem cannot tell the parts apart
from the root alone. Two publications (a Field Guide and an Equipment Manual)
share that root, so opening `field-guide/cover.xml` shows Xylem's guess and
how to correct it.

    xylem --team samples/publication/xylem-team.toml samples/publication/field-guide/cover.xml

or set `XYLEM_TEAM_CONFIG` to that file. Then open File > Document type and
stylesheets (Ctrl+Shift+D):

- **Change type** and choose *Field Guide · Cover*, remembered for *Every
  file in this folder*. The other files in the folder then open as the
  Field Guide part their content fits: front matter or body.
- **Publishing stylesheet**: choose `stylesheets/field-guide.xsl`, for every
  part of the Field Guide. It writes HTML with print CSS, so Preview shows
  the page and Publication PDF can make a PDF with a program such as
  WeasyPrint.
- **Improve the stylesheet**: *Find slow spots* and *Suggest improvements*
  run it on the documents in the folder. It has a few patterns that are
  slow on large publications for Xylem to point out.

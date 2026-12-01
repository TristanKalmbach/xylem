# Document types and stylesheets

A publication is often split into several kinds of document, each with its
own schema, its own editing styles and sometimes its own publishing
stylesheet: a cover, front matter, the body, back matter. In Xylem each kind
is a *document type* (a doctype package, see
[doctype-packages.md](doctype-packages.md)).

**File › Document type and stylesheets** (Ctrl+Shift+D, or a click on the
document type in the status bar) shows, for the document you are editing:

- which document type it is, why Xylem chose it, and the schema and editing
  styles that come with it;
- which publishing stylesheet makes its output, with Preview and PDF;
- buttons that time the stylesheet and suggest improvements to it, run on
  this document or on every document in its folder that it publishes.

The sample in [`samples/publication`](../samples/publication) is set up to
try all of this; its README walks through it.

## How Xylem picks the type

A document that names its schema (`xsi:noNamespaceSchemaLocation`, a
DOCTYPE) gets the type for that schema. Many documents don't, and the parts
of a publication usually share one root element (`<dmodule>`, `<module>`),
so the root alone fits several types. Xylem then guesses: it prefers a type
that has a template for the first elements in the document (a cover type for
a document that starts with `<cover>`), and says so with a strip above the
document:

![The guess strip over a cover that fits several types](images/doctype-guess.png)

**This is right** remembers the guess for the file. **Choose type…** opens
the list of types, grouped by publication and part. *Fits this document*
lists the types whose rules match it, best first; *All types* lists every
loaded type, for documents no rule fits.

![Choosing the Field Guide cover for every file in the folder](images/doctype-choose.png)

The choice is remembered for **this file** or for **every file in this
folder**. A folder choice names the publication rather than one part of it:
each file in the folder gets the part of that publication it fits, judged by
which part's schema the file breaks the fewest rules of. A folder holding a
cover, front matter and chapters therefore opens each file with the right
schema and styles after one choice. Choices are kept in your settings, not in
the documents, so files that go back to a content management system are not
changed.

A new document (File › New) keeps the type it was made with, and saving it
remembers that type for the file.

![File › New lists the types by publication and part](images/new-document.png)

## Publishing stylesheets

When no publishing stylesheet is set up for a document, the window asks for
one:

![Choosing a publishing stylesheet for every part of a publication](images/doctype-publishing.png)

- **Stylesheet** is the stylesheet that publishes the document.
- **Then** is optional: a stylesheet that turns the first one's output into
  HTML, for a stylesheet that makes XSL-FO (an FO-to-HTML stylesheet such as
  `fo2html.xsl`). A stylesheet that writes HTML itself needs none.
- **Use it for** says which documents it publishes: this part only, every
  part of the publication, or every document with this root element.

Saving it adds a publication preview to File › Preferences › Stylesheets,
ahead of the team's, and opens the preview. The team can set the same up for
everyone with `[[preview]]` in the team file; `doctype = "Field_Guide*"`
there means every part of the Field Guide (see
[team-setup.md](team-setup.md)).

![A document with its type and publishing stylesheet set up](images/doctype-setup.png)

## Improving the stylesheet

The last part of the window runs the publishing stylesheet on this document,
or on every document in the folder that it publishes, and opens Check
stylesheet output with the results:

- **Find slow spots** times every template and function and lists them by
  the time spent in them.
- **Suggest improvements** looks for slow and needless patterns (the same
  lookup done twice, whole-document searches that a key would answer,
  numbering that counts from the start of the document) and ranks them by
  the time the timing run found in that code. Most come with a fix that
  can be applied and then proved not to change the output.
- **Check changes** compares the output with the last committed or saved
  version of the stylesheet, so an edit can be shown to change only what it
  should.
- **Run and inspect** runs the stylesheet once and shows the result.

![Suggestions for the sample stylesheet, run on every document in the folder](images/doctype-improve.png)

The tests these buttons run are written to a suite in Xylem's settings
folder. For a lasting set of tests with saved outputs, make a suite of your
own (Check stylesheet output › New); see
[stylesheet-check.md](stylesheet-check.md).

## For package authors

The window and File › New group types by publication and part using the
type's name: `Manual-Cover`, `Manual-Front_Matter` and `Manual` are the
cover, front matter and body of *Manual*. Names that don't follow that
pattern can say it in `doctype.toml`:

```toml
[doctype]
name = "mc"
family = "Maintenance Manual"
part = "Cover"
```

Several folders can hold variants of one type (the same name, imported from
different customizations); the folder name tells them apart and is shown
next to each.

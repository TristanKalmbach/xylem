# Xylem

**A structured XML editor and XSLT stylesheet workbench, in pure Rust.**

Xylem is two tools that share one engine:

- an **editor** for narrative XML (manuals, data modules, publications) that
  shows the document styled the way it will read, uses the schema to keep it
  valid, and saves without disturbing markup you did not touch. It was built
  to replace XMetaL XMAX and handles S1000D issues 2.0 to 6.0;
- a **stylesheet workbench** with its own XSLT 2.0 / XPath 2.0 engine, so
  publishing stylesheets can be run, navigated, checked, profiled and made
  faster with proof that their output has not changed, without Saxon, Java
  or .NET.

It is built and tested on Windows and Linux; macOS should work but has not
been built yet. On Windows the app is a single executable with no runtime
dependencies.

![A manual in the Normal view: structure tree, styled document, schema-guided element list and attribute inspector](docs/images/normal-view.png)

## Document types and stylesheets in one place

A publication is often several kinds of document, such as a cover, front
matter and the body, each with its own schema, editing styles and publishing
stylesheet. **File › Document type and stylesheets** (Ctrl+Shift+D, or a
click on the type in the status bar) shows all of that for the document you
are editing:

- **Which document type it is, and why.** When the document doesn't name its
  schema and several types fit, Xylem says it guessed. Choose the right one
  for the file, or for its whole folder: each file in the folder then gets
  the part it fits (cover, front matter or body), judged by its schema.
- **Which stylesheet publishes it**, with Preview and PDF. Choose one for
  this part, every part of the publication, or every document with that
  root. An FO stylesheet can be followed by an FO-to-HTML step.
- **What the stylesheet costs.** *Find slow spots* and *Suggest
  improvements* run it on this document, or on every document in the folder
  it publishes, and list the slowest templates and the patterns worth
  fixing.

![Document type and stylesheets: the type and why, its schema and styles, the publishing stylesheet, and the improve buttons](docs/images/doctype-setup.png)

See [docs/document-types.md](docs/document-types.md), and
[`samples/publication`](samples/publication) to try it.

## For stylesheet authors

Publishing stylesheets tend to be large, old, shared between many
publications and slow, and changing them is risky because nobody can say
what a change will do to every document. Xylem is built to take that risk
away. See [docs/stylesheet-check.md](docs/stylesheet-check.md) for the
details.

### Prove a change does not alter the output

**Tools › Check stylesheet output** runs a stylesheet on a suite of real
inputs and compares every result with a baseline: the **last committed
version** of the stylesheet (so you see what your uncommitted edits change),
the **saved output** of the publishing system, or **another stylesheet**.
Differences that are not real (byte order marks, generated-ID numbering) are
set aside; every real one is listed with the element and nearest `id` it is
in, and what was there before and after.

![Check stylesheet output: an edit to the warning template changes every warning in three publications](docs/images/stylesheet-check.png)

**Open report** writes the result as one self-contained HTML page to attach
to a change. The same check runs in a build: `xylem-xslt-check suite.toml`
exits non-zero when any output changed. A suite can be made in one step from
a folder of publications the system has already produced (**New…**).

### Replace an FO-to-HTML chain with direct HTML

A publication that is only read on screen does not need to go through
XSL-FO (a page layout for a PDF formatter) and a second stylesheet that
turns the FO back into HTML. To rewrite it as one stylesheet that makes
HTML directly, check it against the old chain: **Then** runs the FO-to-HTML
step on the baseline, and **Compare › By content** compares the two pages by
their text, paragraphs, table cells and images instead of their markup, so
every sentence the new page loses, changes or moves is listed while the new
markup is free to differ. If the publication later needs print, **Publication
PDF** below makes a PDF from the HTML and its print CSS. See
[docs/stylesheet-check.md](docs/stylesheet-check.md#replacing-an-fo-to-html-chain-with-a-stylesheet-that-makes-html).

![Check by content: a direct HTML stylesheet against the FO stylesheet plus FO-to-HTML, with one label that differs](docs/images/stylesheet-check-content.png)

### Find the templates that cost the time

**Time templates** runs the suite with timing on and ranks every template and
function by its own time, total time and number of calls. Click one to open
it.

![Time templates: the xref template takes almost all the time](docs/images/stylesheet-timing.png)

### Fix slow patterns, with proof

**Analyze** reads the stylesheet and everything it includes or imports, looks
for patterns that make stylesheets slow, and ranks what it finds by the time
that code actually took on your suite:

- **Fix**: a rewrite that gives the same result by construction, such as a
  lookup that an `xsl:when` test and the code inside it both evaluate.
- **Suggestion**: a rewrite that is right only under conditions the analyser
  cannot see, such as turning `//chapter[@id = $ref]` into an `xsl:key`
  lookup. **Apply and check** applies one on request.
- **Note**: a costly pattern with no mechanical fix (`xsl:number
  level="any"`, `preceding::`, `//` inside templates), with what to do
  instead.

![Analyze: a fix, and key suggestions for whole-document searches](docs/images/stylesheet-analyze.png)

**Apply fixes** changes only the characters of the expressions it rewrites,
then proves the result: every suite whose stylesheet uses a changed file is
checked against the chosen baseline, and every other stylesheet in
the repository that uses it is compiled. **Undo** puts the files back.

### Find your way around

**Stylesheet references** (F12) lists where a named template, function, key,
mode or variable is defined and every place it is used, across every
stylesheet that includes or imports the file, overrides in other modules
included.

![Stylesheet references: the number template in common.xsl and where it is called](docs/images/stylesheet-references.png)

While a stylesheet is open it is compiled in the background whenever typing
pauses, together with every top-level stylesheet that uses it, so errors show
up with their file and line before anything is run.

![Live stylesheet errors: an undeclared variable reported at its line](docs/images/stylesheet-errors.png)

### Run and preview

- **Run stylesheet** (Ctrl+Shift+R) runs a stylesheet on a document,
  unsaved edits included, and opens the result.
- **Publication preview** (Ctrl+Shift+F5) runs the team's publishing
  stylesheets (and an FO-to-HTML step) on the document an author is editing
  and shows it in the browser, so authors see their real output, numbering
  and boilerplate included.
- **Publication PDF** (Ctrl+Alt+F5) does the same and hands the HTML to an
  HTML-to-PDF program you set up (such as WeasyPrint), so its print CSS
  decides the pages; see [docs/team-setup.md](docs/team-setup.md#pdf-from-html).

### Replace Saxon with confidence

The engine also ships as a C library and a command-line program, so a
publishing system can run its stylesheets on it in place of Saxon (see
[docs/embedding.md](docs/embedding.md)). XSLT 1.0 stylesheets run the way
.NET's processor runs them. Before switching,
`xylem-xslt-check differential` runs every stylesheet in a folder through
both engines on every input and reports every disagreement; a stopped run
carries on where it left off. [docs/design/conformance.md](docs/design/conformance.md)
has the W3C test-suite results.

## For writers and reviewers

- **Styled editing.** The document is shown styled by CSS, with tags
  visible ("Tags on") or as plain formatted text, plus a Source view. The
  XMetaL flavour of CSS that XMAX customizations use (`$PROCINS`,
  `$COMMENT`, counters, generated content) works as-is.
- **Schema-guided.** The XSD or DTD drives editing: only valid elements are
  offered, new elements come with their required content, and validation
  runs as you type.
- **Lossless saving.** Markup you didn't touch is written back byte for byte,
  including entities, quoting, whitespace and encoding.
- **Review.** Tracked changes and comments are kept as XMetaL-style
  processing instructions (not yet checked against files written by XMetaL
  itself); see [docs/track-changes.md](docs/track-changes.md).
- **Everyday tools.** CALS and HTML tables, find and replace (also across a
  folder of files, rewriting only the matched text), Hunspell spell checking,
  a structure tree, an attribute inspector, right-to-left text, and export to
  a standalone HTML page or print preview.
- **Fast and safe.** Incremental layout and collapsible elements keep long
  documents quick; autosave and crash recovery keep work safe.

![Tracked changes and a review comment, with tags shown](docs/images/tracked-changes.png)

### S1000D

A wizard for new data modules and publication modules, DMC and CSDB file
naming, BREX checking, dmRef navigation, a built-in stylesheet,
applicability filtering, and a project view that lists a CSDB folder and
checks the references between its modules; see
[docs/s1000d.md](docs/s1000d.md).

![An S1000D data module in the dark theme, next to the Project tab and its reference check](docs/images/s1000d-project.png)

### Moving from XMAX, and working as a team

- `xylem-import` converts XMAX customizations (`.ctm` folders and `.xac`
  archives) into Xylem doctype packages; see
  [docs/doctype-packages.md](docs/doctype-packages.md).
- Schemas can be chosen by root element or mapped from server URLs to local
  copies, and a team can share packages, schemas, BREX, dictionaries and
  preview settings from one folder; see [docs/team-setup.md](docs/team-setup.md).

## Build and run

You need a Rust stable toolchain (1.88 or later).

```
cargo run --release -p xylem-app -- samples/manual-sample.xml
```

To make the sample doctype package available, add its folder to the package path (or use File › Preferences › Documents and schemas › Add folder…):

```
XYLEM_PACKAGES=samples/doctypes cargo run --release -p xylem-app -- samples/manual-sample.xml
```

The binary is `target/release/xylem` (`xylem.exe` on Windows). On Windows it
has no runtime dependencies.

On Linux (tested on Ubuntu 24.04 under WSL), building needs the usual GUI
development packages and running needs a couple of shared libraries:

```
sudo apt install build-essential pkg-config libxkbcommon-dev libwayland-dev \
    libxcb-render0-dev libxcb-shape0-dev libxcb-xfixes0-dev libgl1-mesa-dev \
    libfontconfig-dev libgtk-3-dev          # to build
sudo apt install libxkbcommon-x11-0 libgl1  # to run
```

Xylem draws with OpenGL. Where no GPU driver is available (for example a
virtual machine), run it on X11 with software rendering:
`env -u WAYLAND_DISPLAY LIBGL_ALWAYS_SOFTWARE=1 xylem`.

## Importing XMAX customizations

```
cargo run --release -p xylem-customize --bin xylem-import -- <customization-folder-or.xac> <out-dir>
cargo run --release -p xylem-customize --bin xylem-import -- --all <root> <out-root>
```

Put the output folders in a package folder; the default is `%APPDATA%\Xylem\doctypes` on Windows. Documents are matched to packages by root element, schema location, DOCTYPE public ID or file name. You can also import from inside the editor with File › Import XMAX customization.

## Sharing settings with a team

A team can keep its doctype packages, schemas, BREX and dictionaries in one
shared folder and point every installation at it with a small
`xylem-team.toml`. Xylem reads it from `XYLEM_TEAM_CONFIG`, from next to the
executable, or from the config folder; see [docs/team-setup.md](docs/team-setup.md).

## S1000D schemas

Xylem never downloads schemas. Get them from www.s1000d.org (each issue's
`xml_schema_flat` folder, or `xml_schema` for 2.0–2.2) and either put them in
`<config folder>/schemas/s1000d/S1000D_4-1/...`, which Xylem picks up on its
own, or:

- Schema folder: set *File › Preferences › Documents and schemas › S1000D schemas* to a folder that contains one sub-folder per issue, for example `S1000D_4-1/…`. `http://www.s1000d.org/S1000D_4-1/...` URLs are then resolved there.
- Catalog: point *Schema catalog* at a `catalog.toml` or an OASIS XML catalog.

## Keyboard

| Keys | Action |
|---|---|
| Enter / Shift+Enter | split element (or apply its FollowedBy rule) / insert line break |
| Ctrl+B / I / U | bold / italic / underline toggle (per package) |
| Ctrl+E | select the current element |
| Tab / Shift+Tab | next / previous table cell |
| F5 / F6 / F8 | Tags On / Normal / Source view |
| F7 | validate |
| Ctrl+Shift+D | document type and stylesheets |
| Ctrl+Shift+F5 | publication preview |
| Ctrl+Alt+F5 | publication PDF (needs a PDF command) |
| Ctrl+F | find and replace |
| Ctrl+Shift+F | find and replace in files |
| Ctrl+click | follow a link (IDREF, href, dmRef) |
| Ctrl+Shift+V | paste as plain text |
| Ctrl+Space | insert an element (or surround the selection) |
| Ctrl+Shift+- / = | collapse / expand the current element |
| Ctrl+Shift+T | track changes on / off |
| Ctrl+Shift+M | new comment |
| Ctrl+Shift+A / R | accept / reject all changes |
| F3 / Shift+F3 | find next / previous |
| F1 | all keyboard shortcuts |

## Workspace layout

| Crate | Purpose |
|---|---|
| `xylem-dom` | Lossless, editable XML tree (arena, byte-exact serialisation, encodings) |
| `xylem-edit` | Editing engine: caret model, structure-aware commands, tables, undo |
| `xylem-style` | CSS engine (XMetaL dialect, cascade, counters, generated content) |
| `xylem-schema` | XSD and DTD grammars, validation, schema-guided editing queries, catalogs |
| `xylem-xpath` | XPath 1.0 |
| `xylem-s1000d` | S1000D detection, codes, references, BREX, templates |
| `xylem-customize` | Doctype packages and the XMAX importer (`xylem-import`) |
| `xylem-xslt-engine` | XSLT 2.0 / XPath 2.0 processor (also runs XSLT 1.0 stylesheets the way .NET's processor does) |
| `xylem-xslt-ffi` | The engine as a C library (`xylem_xslt.dll` / `.so` / `.dylib`) |
| `xylem-xslt-cli` | The engine on the command line (`xylem-xslt transform`, `serve`) |
| `xylem-xslt` | Stylesheet tools: check, profile, analyze, prove, differential, navigation (`xylem-xslt-check`) |
| `xylem-w3c` | Runs the W3C XPath and XSLT test suites against the engine |
| `xylem-app` | The egui/eframe desktop application (`xylem`) |

## Testing

```
cargo test --workspace
XYLEM_SCHEMA_CORPUS=<folder of real XSDs and instances> cargo test -p xylem-schema --release --test corpus -- --ignored --nocapture
XYLEM_XML_CORPUS=<folders or files of real XML> cargo test -p xylem-dom --release --test roundtrip_corpus -- --ignored --nocapture
XYLEM_FUZZ_RUNS=3000 cargo test -p xylem-edit --release random_edits
```

The corpus test checks that every well-formed file saves back byte for byte;
run it on a real content export before relying on Xylem for that content.

The app has a scripted end-to-end harness for UI testing:

```
XYLEM_SCRIPT="caretend Some text;;type Hello;;key Enter;;shot out.png;;save out.xml;;quit" xylem file.xml
```

Steps find their targets by command name, document text or widget label (`cmd SaveAs`, `caret Some text`, `clickui Insert table`), so scripts survive layout changes; `crates/xylem-app/src/script.rs` lists them all. `scripts/e2e-smoke.sh` runs the end-to-end cases and `scripts/ui-screens.sh` screenshots every window in both themes; see [CONTRIBUTING.md](CONTRIBUTING.md).

Scripted runs never open a web browser: Print preview writes its page to `xylem-print` in the temporary folder and reports the path. Set `XYLEM_NO_BROWSER=1` to get the same behaviour outside the harness.

Set `XYLEM_WINDOW_POS=x,y` (and optionally `XYLEM_WINDOW_SIZE=w,h`) to put test windows somewhere out of the way, such as a second monitor; they never take focus. [docs/ui-design.md](docs/ui-design.md) describes the theme and shared UI components.

See [PARITY.md](PARITY.md) for the XMAX feature checklist.

## License

MIT. See [LICENSE](LICENSE).

S1000D schemas are not part of this repository. Point Xylem at your own copy (see "S1000D schemas" above).

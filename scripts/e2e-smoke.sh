#!/usr/bin/env bash
# End-to-end smoke tests that drive the real app through XYLEM_SCRIPT.
#
# Steps find their targets by text, label or command name rather than by
# screen position (see crates/xylem-app/src/script.rs), so the cases survive
# layout changes. Run from the repository root after
# `cargo build --release -p xylem-app`. On Linux, run it headless so no
# window opens on screen:
#
#     LIBGL_ALWAYS_SOFTWARE=1 xvfb-run -a bash scripts/e2e-smoke.sh
#
# On Windows the windows open off-screen; elsewhere XYLEM_WINDOW_POS=x,y
# places them.
set -u
out="${TMPDIR:-/tmp}/xylem-e2e"
mkdir -p "$out"
# The app needs a native path inside XYLEM_SCRIPT (Git Bash on Windows).
native="$(cygpath -m "$out" 2>/dev/null || echo "$out")"
bin=./target/release/xylem
[ -x "$bin.exe" ] && bin="$bin.exe"
fail=0
# On Windows (Git Bash) test windows open off-screen unless told otherwise.
if command -v cygpath > /dev/null 2>&1 && [ -z "${XYLEM_WINDOW_POS:-}" ]; then
    export XYLEM_WINDOW_POS=-20000,-20000
fi

repo="$(pwd -W 2>/dev/null || pwd)"

check() { # name, file, expected substring
    if grep -qF "$3" "$2" 2>/dev/null; then
        echo "ok    $1"
    else
        echo "FAIL  $1"
        fail=1
    fi
}

run() { # name, script, expected substring in the saved XML [, package folder]
    XYLEM_PACKAGES="${4:-samples/doctypes}" XYLEM_SCRIPT="$2;;save $native/$1.xml;;quit" \
        timeout 90 "$bin" samples/manual-sample.xml > /dev/null 2>&1
    check "$1" "$out/$1.xml" "$3"
}

run typing-and-navigation \
    "caretend Inspect the hydraulic lines;;type  Then bleed them.;;key Enter;;type Second step text;;key B ctrl;;type BOLD;;key Home;;key ArrowUp;;key End;;type X;;key Home;;type Y" \
    "YInspect the hydraulic lines Then bleed them.X</para><para>Second step text<b>BOLD</b>.</para>"
run table-dialog \
    "caretend Pa).;;cmd InsertTable;;wait 5;;clickui Insert table;;wait 5;;type A1;;key Tab;;type B1" \
    "<entry>A1</entry><entry>B1</entry>"
check table-dialog-keeps-text "$out/table-dialog.xml" "<para>Torque values are given in N·m; pressure in bar (10<sup>5</sup> Pa).</para>"
# Enter typed in the document goes to the document, not to an open dialog.
run enter-goes-to-document \
    "cmd Shortcuts;;wait 5;;caretend Inspect the hydraulic lines;;key Enter;;type NEXT" \
    "hydraulic lines</para><para>NEXT.</para>"
run surround-palette \
    "select operation;;key Space ctrl;;wait 5;;type i;;key Enter;;wait 5" \
    "<b>safe <i>operation</i></b>"
run split-from-menu \
    "caretend Check the;;cmd SplitElement;;wait 5" \
    "<para>Check the</para><para> fluid level.</para>"
run find-next \
    "cmd Find;;wait 5;;type hydraulic;;wait 3;;clickat 2 4 Press the red;;key F3;;type ONE" \
    "ONE Lift"
run type-after-closing-tag \
    "clickat 400 4 Inspect the hydraulic;;type Z" \
    "lines.Z</para>"
run copy-paste-fragment     "caret This manual describes;;key End shift;;key C ctrl;;caretend Check the fluid level;;paste This manual describes the safe operation of the lift. Read Safety before use.;;wait 5"     "fluid levelThis manual describes the <b>safe operation</b> of the lift. Read <xref linkend=\"safety\">Safety</xref>"
run cut-cell-text     "select Daily;;key X ctrl;;wait 3"     "<entry>Hydraulic hoses</entry><entry></entry>"

# Read-only elements: a copy of the sample package with <warning> locked.
rm -rf "$out/ro" && cp -r samples/doctypes "$out/ro"
sed -i 's/^\[behaviour\]$/[behaviour]\nread_only_elements = ["warning"]/' "$out/ro/manual/doctype.toml"
run read-only-element     "caretend Never stand under;;type ZZ;;key BackSpace;;key BackSpace;;key BackSpace;;wait 3"     "<warning><para>Never stand under a raised load.</para></warning>" "$native/ro"

# File > Import XMAX customization, then open a document that uses it.
rm -rf "$out/pk" "$out/cfg" && mkdir -p "$out/pk"
XYLEM_CONFIG_DIR="$native/cfg" XYLEM_PACKAGES="$native/pk"     XYLEM_SCRIPT="pick $repo/samples/xmax/Memo/Memo.ctm;;cmd ImportXmax;;wait 20;;quit"     timeout 90 "$bin" samples/manual-sample.xml > /dev/null 2>&1
check import-from-menu "$out/pk/Memo/doctype.toml" 'schema = "Memo.xsd"'

# Ctrl+click on a link to another file opens it at the #id.
mkdir -p "$out/links"
printf '<doc><p>See <link href="b.xml#second">the second part</link>.</p></doc>
' > "$out/links/a.xml"
printf '<doc><p id="first">First.</p><p id="second">Second.</p></doc>
' > "$out/links/b.xml"
XYLEM_CONFIG_DIR="$native/cfg" XYLEM_SCRIPT="ctrlclickat 4 6 the second part;;wait 10;;type X;;save $native/link.xml;;quit"     timeout 90 "$bin" "$native/links/a.xml" > /dev/null 2>&1
check follow-file-link "$out/link.xml" '<p id="second">XSecond.</p>'

# Edit > Find in files: replace across a folder. The open document is
# clean, so it is rewritten on disk and reloaded; the other file is
# rewritten without being opened, and its id attribute is left alone.
rm -rf "$out/ff" "$out/cfg-ff" && mkdir -p "$out/ff"
printf '<doc><p>The pump is primed.</p></doc>\n' > "$out/ff/a.xml"
printf '<doc><p id="pump">Check the pump &amp; seals.</p></doc>\n' > "$out/ff/b.xml"
XYLEM_CONFIG_DIR="$native/cfg-ff" XYLEM_SCRIPT="key F ctrl shift;;wait 5;;type pump;;key Enter;;wait 30;;clickui Replace with;;type valve;;clickui Replace all…;;wait 20;;clickui Replace;;wait 30;;save $native/ff-open.xml;;quit" \
    timeout 90 "$bin" "$native/ff/a.xml" > /dev/null 2>&1
check find-in-files-reloads-open "$out/ff-open.xml" "<p>The valve is primed.</p>"
check find-in-files-writes-closed "$out/ff/b.xml" '<doc><p id="pump">Check the valve &amp; seals.</p></doc>'

# Project tab: scan the sample folder, put the caret in the publication
# module's entry title and insert a reference to the lift cylinder module.
# Where it lands depends on whether the S1000D schemas are installed (with
# them it goes after the title), so only the reference itself is checked.
rm -rf "$out/cfg-project"
XYLEM_CONFIG_DIR="$native/cfg-project" XYLEM_SCRIPT="pick $repo/samples/s1000d;;cmd ShowProject;;wait 5;;cmd ProjectFolder;;wait 30;;caretend Hydraulic system;;wait 5;;clickui DMC-XYLEM-A-29-20-00-00A-040A-A;;wait 10;;clickui Insert reference;;wait 10;;save $native/pm.xml;;quit" \
    timeout 90 "$bin" "$repo/samples/s1000d/PMC-XYLEM-00000-00001-00_001-00_en-US.XML" > /dev/null 2>&1
check project-insert-reference "$out/pm.xml" '<dmRef><dmRefIdent><dmCode modelIdentCode="XYLEM" systemDiffCode="A" systemCode="29" subSystemCode="2"'

# Zoom and the last session survive a restart.
rm -rf "$out/cfg2"
XYLEM_CONFIG_DIR="$native/cfg2" XYLEM_PACKAGES=samples/doctypes XYLEM_SCRIPT="key Plus ctrl;;quit"     timeout 90 "$bin" "$repo/samples/manual-sample.xml" > /dev/null 2>&1
XYLEM_CONFIG_DIR="$native/cfg2" XYLEM_PACKAGES=samples/doctypes XYLEM_SCRIPT="save $native/restored.xml;;quit"     timeout 90 "$bin" > /dev/null 2>&1
check session-restore "$out/restored.xml" "Hydraulic Lift Operator Manual"
check zoom-persists "$out/cfg2/app.ron" "zoom:1.1"

# Track changes (Ctrl+Shift+T): typing becomes one insertion, Backspace a
# deletion, and Accept all (Ctrl+Shift+A) turns them into plain edits. The
# author is the login name, so only the parts after it are checked.
rm -rf "$out/cfg3"
XYLEM_CONFIG_DIR="$native/cfg3" XYLEM_PACKAGES=samples/doctypes \
    XYLEM_SCRIPT="key T ctrl shift;;caretend Inspect the hydraulic lines;;type  Then bleed them.;;key Enter;;type More;;save $native/tracked-typing.xml;;quit" \
    timeout 90 "$bin" samples/manual-sample.xml > /dev/null 2>&1
check tracked-typing-start "$out/tracked-typing.xml" 'lines<?xm-insertion_mark_start author="'
# Enter inside your own insertion makes the break part of it.
check tracked-typing-end "$out/tracked-typing.xml" ' Then bleed them.</para>'
check tracked-after-enter "$out/tracked-typing.xml" 'More<?xm-insertion_mark_end?>.</para>'
starts=$(grep -o 'xm-insertion_mark_start' "$out/tracked-typing.xml" | wc -l)
ends=$(grep -o 'xm-insertion_mark_end' "$out/tracked-typing.xml" | wc -l)
if [ "$starts" -eq 1 ] && [ "$ends" -eq 1 ]; then echo "ok    tracked-marks-paired"; else echo "FAIL  tracked-marks-paired"; fail=1; fi
XYLEM_CONFIG_DIR="$native/cfg3" XYLEM_PACKAGES=samples/doctypes \
    XYLEM_SCRIPT="key T ctrl shift;;caretend Inspect the hydraulic lines;;key Backspace;;key Backspace;;key Backspace;;key Backspace;;key Backspace;;type hoses;;save $native/tracked-mid.xml;;key A ctrl shift;;wait 3;;save $native/accept-all.xml;;quit" \
    timeout 90 "$bin" samples/manual-sample.xml > /dev/null 2>&1
check tracked-deletion "$out/tracked-mid.xml" 'data="lines"?><?xm-insertion_mark_start author="'
check tracked-replacement "$out/tracked-mid.xml" 'hoses<?xm-insertion_mark_end?>.</para>'
check accept-all "$out/accept-all.xml" '<para>Inspect the hydraulic hoses.</para>'
# Splitting, joining and moving are tracked: Reject all gives back the file
# byte for byte.
same() { # name, file
    if cmp -s "$2" samples/manual-sample.xml; then echo "ok    $1"; else echo "FAIL  $1"; fail=1; fi
}
for case in "split|caret lines.;;key Enter" "join|caret Torque values;;key Backspace" "move|caret Pump seals;;cmd TableRowUp"; do
    name=${case%%|*}
    XYLEM_CONFIG_DIR="$native/cfg3" XYLEM_PACKAGES=samples/doctypes         XYLEM_SCRIPT="key T ctrl shift;;${case#*|};;save $native/tracked-$name.xml;;cmd ResolveAll reject;;wait 3;;save $native/rejected-$name.xml;;quit"         timeout 90 "$bin" samples/manual-sample.xml > /dev/null 2>&1
    check "tracked-$name" "$out/tracked-$name.xml" '<?xm-insertion_mark_start author="'
    same "reject-$name" "$out/rejected-$name.xml"
done
# More tracked editing, each driven through the app: the Delete key and
# paste are tracked; a paragraph break inside your own insertion goes with
# it on Reject all; deleting what you just typed leaves no trace; deleting
# across inline markup is tracked and Reject all restores it.
tracked() { # name, steps
    XYLEM_CONFIG_DIR="$native/cfg3" XYLEM_PACKAGES=samples/doctypes         XYLEM_SCRIPT="key T ctrl shift;;$2;;save $native/$1.xml;;quit"         timeout 90 "$bin" samples/manual-sample.xml > /dev/null 2>&1
}
tracked tracked-delete-key "caret hydraulic lines;;key Delete"
check tracked-delete-key "$out/tracked-delete-key.xml" 'data="h"?>'
tracked tracked-paste "caretend Check the fluid level;;paste PASTED"
check tracked-paste "$out/tracked-paste.xml" 'PASTED<?xm-insertion_mark_end?>'
tracked tracked-enter-in-insertion "caretend Check the fluid level;;type XY;;key ArrowLeft;;key Enter;;save $native/tracked-enter-mid.xml;;cmd ResolveAll reject;;wait 3"
check tracked-enter-split "$out/tracked-enter-mid.xml" 'X</para><para>Y<?xm-insertion_mark_end?>'
same tracked-enter-in-insertion "$out/tracked-enter-in-insertion.xml"
tracked tracked-delete-own "caretend Check the fluid level;;type XY;;save $native/tracked-own-mid.xml;;key Backspace;;key Backspace"
check tracked-own-typed "$out/tracked-own-mid.xml" 'XY<?xm-insertion_mark_end?>'
same tracked-delete-own "$out/tracked-delete-own.xml"
tracked tracked-inline "caret describes the;;key ArrowRight ctrl shift;;key ArrowRight ctrl shift;;key ArrowRight ctrl shift;;key ArrowRight ctrl shift;;key ArrowRight ctrl shift;;key Delete;;save $native/tracked-inline-marks.xml;;cmd ResolveAll reject;;wait 3"
check tracked-inline-deleted "$out/tracked-inline-marks.xml" 'xm-deletion_mark'
same tracked-inline-restored "$out/tracked-inline.xml"
# Saving keeps the previous version, and the lock file goes when the
# document is closed.
rm -rf "$out/safe" && mkdir -p "$out/safe/docs" && cp samples/manual-sample.xml "$out/safe/docs/s.xml"
XYLEM_CONFIG_DIR="$native/safe/cfg" XYLEM_PACKAGES=samples/doctypes     XYLEM_SCRIPT="caretend Inspect the hydraulic lines;;type SAVED;;key S ctrl;;wait 5;;quit"     timeout 90 "$bin" "$native/safe/docs/s.xml" > /dev/null 2>&1
check save-writes-file "$out/safe/docs/s.xml" "hydraulic linesSAVED"
check save-keeps-backup "$(ls "$out"/safe/cfg/backups/*/s.*.xml 2>/dev/null | head -1)" "Inspect the hydraulic lines.</para>"
if ls -a "$out/safe/docs" | grep -q lock; then echo "FAIL  lock-removed-on-close"; fail=1; else echo "ok    lock-removed-on-close"; fi
# Tools > Run stylesheet on the built-in engine: the result is written as
# xsl:output asks and labelled as the UTF-8 file it is.
rm -rf "$out/run" && mkdir -p "$out/run"
TMP="$native/run" TEMP="$native/run" TMPDIR="$native/run" XYLEM_CONFIG_DIR="$native/run/cfg" XYLEM_PACKAGES=samples/doctypes     XYLEM_SCRIPT="cmd RunStylesheet;;wait 5;;clickui As xsl:output asks;;clickui Run;;wait 40;;quit"     timeout 120 "$bin" "$repo/samples/manual-sample.xml" "$repo/samples/xslt/manual-to-html.xsl" > /dev/null 2>&1
check run-stylesheet "$out/run/xylem-run/manual-sample-result.html" '<h2>2. Safety</h2>'
check run-stylesheet-utf8 "$out/run/xylem-run/manual-sample-result.html" 'charset=utf-8'
# File > Publication preview from a team configuration, one step: an HTML
# result is named .html (and would open in the browser), with the
# configured parameters applied.
rm -rf "$out/preview" && mkdir -p "$out/preview"
cat > "$out/preview/xylem-team.toml" <<TEAM
[[preview]]
name = "Manual"
root = "manual"
stylesheet = "$repo/samples/xslt/manual-to-html.xsl"
params = { mode = "draft" }
TEAM
TMP="$native/preview" TEMP="$native/preview" TMPDIR="$native/preview" XYLEM_TEAM_CONFIG="$native/preview/xylem-team.toml"     XYLEM_CONFIG_DIR="$native/preview/cfg" XYLEM_PACKAGES=samples/doctypes     XYLEM_SCRIPT="cmd PublicationPreview;;wait 40;;quit"     timeout 120 "$bin" "$repo/samples/manual-sample.xml" > /dev/null 2>&1
check preview-html "$out/preview/xylem-preview/manual-sample.html" '<p class="banner">Draft</p>'
# Written as xsl:output asks, so a browser reads it: the empty list item
# is not self-closed.
check preview-html-form "$out/preview/xylem-preview/manual-sample.html" '<p></p>'
# File > Publication PDF: the same preview handed to the PDF command. A
# copy stands in for a real HTML-to-PDF program, so the ".pdf" is the page.
rm -rf "$out/preview-pdf" && mkdir -p "$out/preview-pdf"
cp "$out/preview/xylem-team.toml" "$out/preview-pdf/xylem-team.toml"
TMP="$native/preview-pdf" TEMP="$native/preview-pdf" TMPDIR="$native/preview-pdf" XYLEM_TEAM_CONFIG="$native/preview-pdf/xylem-team.toml"     XYLEM_PDF_COMMAND="cp {input} {output}" XYLEM_CONFIG_DIR="$native/preview-pdf/cfg" XYLEM_PACKAGES=samples/doctypes     XYLEM_SCRIPT="cmd PublicationPdf;;wait 40;;quit"     timeout 120 "$bin" "$repo/samples/manual-sample.xml" > /dev/null 2>&1
check preview-pdf "$out/preview-pdf/xylem-preview/manual-sample.pdf" '<p class="banner">Draft</p>'
# Document type and stylesheets: the sample publication's cover is guessed
# as another publication's cover; choosing the Field Guide for the whole
# folder and its stylesheet for every part makes the front matter (another
# part, told apart by its schema) publish with that stylesheet.
rm -rf "$out/pub" "$out/pub-tmp" && cp -r samples/publication/field-guide "$out/pub" && mkdir -p "$out/pub-tmp"
pubteam="$repo/samples/publication/xylem-team.toml"
XYLEM_NO_BROWSER=1 XYLEM_TEAM_CONFIG="$pubteam" XYLEM_CONFIG_DIR="$native/pub-cfg"     XYLEM_SCRIPT="cmd DocumentSetup pick;;wait 4;;clickui Field_Guide-Cover;;clickui Every file in this folder;;clickui Use this type;;wait 3;;pick $repo/samples/publication/stylesheets/field-guide.xsl;;clickui Choose the publishing stylesheet;;clickui Every part of Field Guide (cover, front matter, body…);;clickui Save and preview;;wait 20;;quit"     timeout 120 "$bin" "$native/pub/cover.xml" > /dev/null 2>&1
TMP="$native/pub-tmp" TEMP="$native/pub-tmp" TMPDIR="$native/pub-tmp" XYLEM_NO_BROWSER=1 XYLEM_TEAM_CONFIG="$pubteam" XYLEM_CONFIG_DIR="$native/pub-cfg"     XYLEM_SCRIPT="cmd PublicationPreview;;wait 30;;quit"     timeout 120 "$bin" "$native/pub/front-matter.xml" > /dev/null 2>&1
check doctype-folder-choice "$out/pub-tmp/xylem-preview/front-matter.html" '<h2>Safety summary</h2>'
# Right-to-left text: a click inside a Hebrew word finds that word (the
# layout maps the visual line back to the text), and the arrow keys move
# through right-to-left text the way it reads.
cp samples/rtl-sample.xml "$out/rtl.xml"
XYLEM_CONFIG_DIR="$native/cfg-rtl" XYLEM_SCRIPT="cmd View normal;;wait 10;;dblclickat -6 8 בדוק את;;wait 3;;type Q;;save $native/rtl-click.xml;;quit"     timeout 90 "$bin" "$native/rtl.xml" > /dev/null 2>&1
check rtl-click-finds-word "$out/rtl-click.xml" 'הבטיחות. Q את רמת'
cp samples/rtl-sample.xml "$out/rtl.xml"
XYLEM_CONFIG_DIR="$native/cfg-rtl" XYLEM_SCRIPT="cmd View normal;;wait 10;;caret בדוק את;;key ArrowLeft;;type Z;;save $native/rtl-arrow.xml;;quit"     timeout 90 "$bin" "$native/rtl.xml" > /dev/null 2>&1
check rtl-arrow-reads-forward "$out/rtl-arrow.xml" 'בZדוק את'
exit $fail

//! A stylesheet rewritten to make HTML directly, checked against the
//! two-step chain it replaces (a stylesheet that makes XSL-FO, then an
//! FO-to-HTML stylesheet), comparing the pages by content.

use std::path::Path;
use std::sync::atomic::AtomicBool;
use xylem_xslt::{Baseline, CheckEnv, CheckReport, CompareMode, Host, Outcome, Suite, check};

const INPUT: &str = r#"<manual><chapter id="c1"><title>Safety</title>
<para>Never stand under a raised load.</para><para>Check the <b>fluid</b> level.</para>
</chapter></manual>"#;

const TO_FO: &str = r#"<xsl:stylesheet version="2.0" xmlns:xsl="http://www.w3.org/1999/XSL/Transform"
    xmlns:fo="http://www.w3.org/1999/XSL/Format">
  <xsl:template match="/">
    <fo:root><fo:page-sequence master-reference="p"><fo:flow flow-name="body">
      <xsl:apply-templates select="manual/chapter"/>
    </fo:flow></fo:page-sequence></fo:root>
  </xsl:template>
  <xsl:template match="chapter">
    <fo:block id="{@id}"><fo:block font-size="14pt"><xsl:value-of select="title"/></fo:block>
      <xsl:apply-templates select="para"/></fo:block>
  </xsl:template>
  <xsl:template match="para"><fo:block space-before="4pt"><xsl:apply-templates/></fo:block></xsl:template>
  <xsl:template match="b"><fo:inline font-weight="bold"><xsl:apply-templates/></fo:inline></xsl:template>
</xsl:stylesheet>"#;

/// A generic FO-to-HTML step: blocks become divs with inline styles.
const FO_TO_HTML: &str = r#"<xsl:stylesheet version="1.0" xmlns:xsl="http://www.w3.org/1999/XSL/Transform"
    xmlns:fo="http://www.w3.org/1999/XSL/Format">
  <xsl:output method="html"/>
  <xsl:template match="/"><html><head><title>Output</title></head><body><xsl:apply-templates select="//fo:flow/*"/></body></html></xsl:template>
  <xsl:template match="fo:block"><div style="font-size:{@font-size}"><xsl:if test="@id"><xsl:attribute name="id"><xsl:value-of select="@id"/></xsl:attribute></xsl:if><xsl:apply-templates/></div></xsl:template>
  <xsl:template match="fo:inline"><span style="font-weight:{@font-weight}"><xsl:apply-templates/></span></xsl:template>
</xsl:stylesheet>"#;

/// The rewrite: HTML straight from the source, with different markup.
const TO_HTML: &str = r#"<xsl:stylesheet version="2.0" xmlns:xsl="http://www.w3.org/1999/XSL/Transform">
  <xsl:output method="html"/>
  <xsl:template match="/"><html><body><xsl:apply-templates select="manual/chapter"/></body></html></xsl:template>
  <xsl:template match="chapter"><section id="{@id}"><h2><xsl:value-of select="title"/></h2><xsl:apply-templates select="para"/></section></xsl:template>
  <xsl:template match="para"><p><xsl:apply-templates/></p></xsl:template>
  <xsl:template match="b"><strong><xsl:apply-templates/></strong></xsl:template>
</xsl:stylesheet>"#;

fn run(dir: &Path, suite_text: &str, candidate: &str) -> CheckReport {
    std::fs::write(dir.join("suite.toml"), suite_text).unwrap();
    std::fs::write(dir.join("to-html.xsl"), candidate).unwrap();
    let suite = Suite::load(&dir.join("suite.toml")).unwrap();
    let host = Host::builtin();
    let cancel = AtomicBool::new(false);
    let mut progress = |_: String| {};
    check(
        &suite,
        &dir.join("to-html.xsl"),
        &Baseline::Stylesheet(dir.join("to-fo.xsl")),
        CheckEnv {
            host: &host,
            work: &dir.join("work"),
            progress: &mut progress,
            cancel: &cancel,
        },
    )
}

#[test]
fn a_direct_html_stylesheet_is_checked_against_the_fo_chain() {
    let dir = std::env::temp_dir().join(format!("xylem-two-step-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("manual.xml"), INPUT).unwrap();
    std::fs::write(dir.join("to-fo.xsl"), TO_FO).unwrap();
    std::fs::write(dir.join("fo-to-html.xsl"), FO_TO_HTML).unwrap();
    let suite = "baseline_then = \"fo-to-html.xsl\"\ncompare = \"content\"\n[[test]]\ninput = \"manual.xml\"\n";

    // Same content, different markup: the same by content.
    let same = run(&dir, suite, TO_HTML);
    assert!(same.error.is_none(), "{:?}", same.error);
    assert_eq!(same.compare, CompareMode::Content);
    assert!(
        matches!(same.results[0].outcome, Outcome::Identical { .. }),
        "{:?}",
        same.results[0].outcome
    );
    assert!(same.describe_baseline().ends_with(", then fo-to-html.xsl"));
    // The baseline that was compared is the second step's HTML.
    let base = std::fs::read_to_string(same.results[0].baseline_output.as_ref().unwrap()).unwrap();
    assert!(base.contains("<div"), "{base}");

    // A changed sentence is reported, at its place in the old page.
    let changed = TO_HTML.replace(
        "<xsl:template match=\"para\"><p>",
        "<xsl:template match=\"para\"><p>Note: ",
    );
    let report = run(&dir, suite, &changed);
    let Outcome::Different(c) = &report.results[0].outcome else {
        panic!("{:?}", report.results[0].outcome);
    };
    assert_eq!(c.count, 1);
    assert_eq!(
        c.differences[0].baseline,
        "Never stand under a raised load.\nCheck the fluid level."
    );
    assert_eq!(c.differences[0].near_id.as_deref(), Some("c1"));

    // Compared exactly, the markup differs everywhere.
    let exact = suite.replace("compare = \"content\"\n", "");
    let report = run(&dir, &exact, TO_HTML);
    assert!(matches!(report.results[0].outcome, Outcome::Different(_)));

    // A second step that fails says so.
    std::fs::write(dir.join("fo-to-html.xsl"), "<not a stylesheet").unwrap();
    let report = run(&dir, suite, TO_HTML);
    match &report.results[0].outcome {
        Outcome::Failed(e) => assert!(e.contains("second step"), "{e}"),
        other => panic!("{other:?}"),
    }
}

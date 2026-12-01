//! File > Publication preview: runs the publishing stylesheets set up in the
//! team configuration on the document as it is in the editor (unsaved edits
//! included) and opens the result in the browser. With an FO-to-HTML
//! stylesheet that is a readable page with the real content, numbering and
//! boilerplate; it is not paginated like the PDF.
//!
//! File > Publication PDF goes one step further: the HTML is handed to the
//! HTML-to-PDF program set up in Preferences or the team configuration (see
//! [`crate::pdf`]), and the PDF opens instead. File > Export to PDF uses the
//! same background job for the exported page.

use super::XylemApp;
use crate::team::PreviewConfig;
use std::collections::BTreeMap;
use std::path::PathBuf;
use std::sync::mpsc::{Receiver, channel};
use std::time::Instant;
use xylem_xslt::Host;

#[derive(Default)]
pub struct PreviewState {
    job: Option<Receiver<Result<(Done, u128), String>>>,
}

/// What a finished background job made.
pub(super) enum Done {
    /// The preview's own output: an HTML page, or XSL-FO/XML to open in Xylem.
    Preview(PathBuf),
    /// A PDF made from the preview.
    Pdf(PathBuf),
    /// File > Export to PDF wrote this file.
    Exported(PathBuf),
}

fn run_preview(
    host: &Host,
    cfg: &PreviewConfig,
    input: PathBuf,
    dir: PathBuf,
    stem: &str,
) -> Result<PathBuf, String> {
    let fo = dir.join(format!("{stem}.fo"));
    // A two-step preview's first result is what a publishing service saves
    // and hands to the second step. A one-step result is the page itself,
    // so it is written as its `xsl:output` asks: the saved-document form
    // writes empty elements as `<div />`, which a browser reads as an open tag.
    let mut host = host.clone();
    host.serialize = cfg.html.is_none();
    let first = host.run(
        &cfg.stylesheet,
        &[(input, fo.clone())],
        &cfg.param_strings(),
        false,
    );
    if let Some(e) = first
        .error
        .or_else(|| first.jobs.first().and_then(|j| j.error.clone()))
    {
        return Err(format!(
            "The publication stylesheet failed: {}",
            super::run_ui::readable_error(&e, 8)
        ));
    }
    let Some(html_sheet) = &cfg.html else {
        // One step: the stylesheet's own output, named for what it is (an
        // HTML page opens in the browser, XSL-FO or XML in Xylem).
        let bytes = std::fs::read(&fo).map_err(|e| format!("{}: {e}", fo.display()))?;
        let named = fo.with_extension(super::run_ui::result_extension(&bytes));
        if named != fo {
            std::fs::rename(&fo, &named).map_err(|e| format!("{}: {e}", named.display()))?;
        }
        return Ok(named);
    };
    let html = dir.join(format!("{stem}.html"));
    // The second step runs as a publishing service runs it on text it
    // already has: the FO is read as it is and the HTML written as the
    // stylesheet's xsl:output asks.
    let mut html_host = host.clone();
    html_host.serialize = true;
    let second = html_host.run(html_sheet, &[(fo, html.clone())], &BTreeMap::new(), false);
    if let Some(e) = second
        .error
        .or_else(|| second.jobs.first().and_then(|j| j.error.clone()))
    {
        return Err(format!(
            "Turning the output into HTML failed: {}",
            super::run_ui::readable_error(&e, 8)
        ));
    }
    Ok(html)
}

impl XylemApp {
    /// The HTML-to-PDF command: Preferences, then the team configuration,
    /// then `XYLEM_PDF_COMMAND`.
    pub(super) fn pdf_command(&self) -> Option<String> {
        crate::pdf::configured_command(&self.settings.pdf_command, self.team.pdf_command.as_deref())
    }

    /// Runs `work` on a background thread; [`Self::poll_preview`] reports
    /// the result. One job at a time.
    pub(super) fn start_job(
        &mut self,
        message: String,
        work: impl FnOnce() -> Result<Done, String> + Send + 'static,
    ) {
        if self.preview.job.is_some() {
            return self.toast("A preview or PDF is already being made.", false);
        }
        let (tx, rx) = channel();
        self.preview.job = Some(rx);
        self.toast(message, false);
        std::thread::spawn(move || {
            let started = Instant::now();
            let _ = tx.send(work().map(|d| (d, started.elapsed().as_millis())));
        });
    }

    /// File > Publication preview, or with `pdf` File > Publication PDF.
    pub(super) fn publication_preview(&mut self, pdf: bool) {
        if self.preview.job.is_some() {
            return self.toast("A preview or PDF is already being made.", false);
        }
        let pdf_command = if pdf {
            match self.pdf_command() {
                Some(c) => Some(c),
                None => {
                    return self.toast(
                        format!("No PDF command is set up. {}", crate::pdf::HOW_TO_SET_UP),
                        true,
                    );
                }
            }
        } else {
            None
        };
        let Some(ds) = self.docs.get(self.active) else {
            return;
        };
        let facts = crate::team::DocFacts::of(&ds.editor.doc, ds.path.as_deref());
        // The user's own previews first, then the team's.
        let Some(cfg) = self
            .settings
            .preview
            .iter()
            .filter_map(|p| p.to_config())
            .chain(self.team.preview.iter().cloned())
            .find(|p| p.applies_to(&facts))
        else {
            return self.toast(
                format!(
                    "No publication preview is set up for <{}> documents. Add one in File > \
                     Preferences > Stylesheets, or for everyone in the team configuration \
                     ([[preview]], see docs/stylesheet-check.md).",
                    facts.root
                ),
                true,
            );
        };
        let engine = self
            .settings
            .xslt_host
            .clone()
            .or_else(|| self.team.xslt_host.clone())
            .or_else(|| std::env::var_os("XYLEM_XSLT_HOST").map(PathBuf::from))
            // Xylem's own engine unless another is chosen.
            .unwrap_or_else(|| PathBuf::from(xylem_xslt::host::BUILTIN));
        let stem = crate::html_export::safe_file_stem(
            &ds.path
                .as_ref()
                .and_then(|p| p.file_stem())
                .map(|s| s.to_string_lossy().into_owned())
                .unwrap_or_else(|| "preview".into()),
        );
        let dir = std::env::temp_dir().join("xylem-preview");
        let input = dir.join(format!("{stem}-input.xml"));
        // The document as it is in the editor, unsaved edits included.
        let bytes = ds.editor.doc.to_bytes();
        if let Err(e) = std::fs::create_dir_all(&dir).and_then(|_| std::fs::write(&input, bytes)) {
            return self.toast(format!("Could not write the preview input: {e}"), true);
        }
        let mut host = Host::new(engine);
        host.allow_scripts = self.team.xslt_allow_scripts;
        host.label_utf8 = true;
        let name = cfg.name.clone().unwrap_or_else(|| "publication".into());
        let message = if pdf_command.is_some() {
            format!("Making the {name} PDF…")
        } else {
            format!("Making the {name} preview…")
        };
        self.start_job(message, move || {
            let out = run_preview(&host, &cfg, input, dir, &stem)?;
            let Some(command) = pdf_command else {
                return Ok(Done::Preview(out));
            };
            if out.extension().is_none_or(|e| e != "html") {
                return Err(format!(
                    "The preview is not HTML, so there is nothing to make a PDF from. \
                     The stylesheet wrote {}.",
                    out.display()
                ));
            }
            let pdf = out.with_extension("pdf");
            crate::pdf::make_pdf(&command, &out, &pdf)?;
            Ok(Done::Pdf(pdf))
        });
    }

    /// Scripted runs, screenshots and `XYLEM_NO_BROWSER` write files
    /// without opening them.
    fn headless(&self) -> bool {
        self.script.is_some()
            || self.screenshot.is_some()
            || std::env::var_os("XYLEM_NO_BROWSER").is_some()
    }

    pub(super) fn poll_preview(&mut self, ctx: &egui::Context) {
        let Some(rx) = &self.preview.job else { return };
        match rx.try_recv() {
            Err(std::sync::mpsc::TryRecvError::Empty) => {
                ctx.request_repaint_after(std::time::Duration::from_millis(250));
            }
            Err(std::sync::mpsc::TryRecvError::Disconnected) => {
                self.preview.job = None;
                self.toast("The preview stopped unexpectedly.", true);
            }
            Ok(Err(e)) => {
                self.preview.job = None;
                self.toast(e, true);
            }
            Ok(Ok((Done::Exported(path), _))) => {
                self.preview.job = None;
                self.toast(format!("Exported {}", path.display()), false);
            }
            Ok(Ok((Done::Pdf(path), ms))) => {
                self.preview.job = None;
                if self.headless() {
                    return self.toast(
                        format!("PDF written to {} ({ms} ms)", path.display()),
                        false,
                    );
                }
                match crate::html_export::open_in_browser(&path) {
                    Ok(()) => {
                        self.toast(format!("PDF opened ({:.1} s).", ms as f64 / 1000.0), false)
                    }
                    Err(e) => self.toast(
                        format!("Could not open the PDF ({e}); it is {}", path.display()),
                        true,
                    ),
                }
            }
            Ok(Ok((Done::Preview(path), ms))) => {
                self.preview.job = None;
                let is_html = path.extension().is_some_and(|e| e == "html");
                if !is_html {
                    // No HTML step: show the stylesheet's output itself.
                    self.open_path(path);
                    return;
                }
                if self.headless() {
                    return self.toast(
                        format!("Preview written to {} ({ms} ms)", path.display()),
                        false,
                    );
                }
                match crate::html_export::open_in_browser(&path) {
                    Ok(()) => self.toast(
                        format!(
                            "Preview opened in your browser ({:.1} s).",
                            ms as f64 / 1000.0
                        ),
                        false,
                    ),
                    Err(e) => self.toast(
                        format!(
                            "Could not open a browser ({e}); the preview is {}",
                            path.display()
                        ),
                        true,
                    ),
                }
            }
        }
    }
}

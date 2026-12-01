//! File > Document type and stylesheets (Ctrl+Shift+D, or a click on the
//! document type in the status bar): one place that says, for the open
//! document, which document type it is and why, which schema and editing
//! styles that brings, and which publishing stylesheet makes its output;
//! and lets the user change each of them and look for slow spots and
//! improvements in the stylesheet, run on this document or on the
//! documents like it in its folder.
//!
//! Several document types often share a root element (a publication's
//! cover, front matter and body are all `<dmodule>`), and documents saved
//! without a schema location say nothing else about their type. Xylem then
//! guesses; the guess is shown, and the user's choice is remembered for the
//! file or for its whole folder (see [`crate::settings::DoctypeChoice`]).

use super::XylemApp;
use crate::doc::TypeChoice;
use crate::settings::UserPreview;
use crate::team::PreviewConfig;
use crate::ui::{Tone, icon, palette, theme::size};
use egui::RichText;
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use xylem_customize::{BODY_PART, DoctypePackage};

/// The most documents from a folder that a stylesheet is timed on.
const MAX_FOLDER_TESTS: usize = 40;
/// Files looked at in a folder when finding documents like this one.
const MAX_FOLDER_SCAN: usize = 400;

/// Who a new publishing stylesheet setting applies to.
#[derive(Clone, Copy, PartialEq, Eq, Default)]
enum Scope {
    /// Documents of this type only.
    #[default]
    ThisType,
    /// Every part of the publication type (cover, front matter, body…).
    Family,
    /// Every document with this root element.
    Root,
}

/// Which documents the stylesheet is timed and analysed on.
#[derive(Clone, Copy, PartialEq, Eq, Default)]
enum TestOn {
    #[default]
    ThisDocument,
    Folder,
}

#[derive(Default)]
pub struct DocSetupState {
    pub open: bool,
    /// The type list is showing.
    picking: bool,
    filter: String,
    /// List every type, not only the ones that fit.
    show_all: bool,
    /// The type picked in the list (package id).
    selected: Option<String>,
    /// Remember the choice for the whole folder.
    for_folder: bool,
    /// The publishing stylesheet form is showing (no stylesheet yet, or
    /// the user is changing it).
    editing_publish: bool,
    form_stylesheet: Option<PathBuf>,
    form_html: Option<PathBuf>,
    form_params: String,
    form_scope: Scope,
    test_on: TestOn,
    /// The documents in the active one's folder that its publishing
    /// stylesheet applies to: (folder, stylesheet, files).
    like_this: Option<(PathBuf, String, Vec<PathBuf>)>,
    /// The document the window was last filled for.
    doc_id: Option<u64>,
}

/// What the window asks the app to do once it has been drawn.
enum Act {
    StartPicking,
    StopPicking,
    UseType(String),
    KeepGuess,
    OpenFile(PathBuf),
    Preview(bool),
    EditPublish,
    CancelPublish,
    SavePublish,
    FindLikeThis,
    Time,
    Analyze,
    Check,
    RunAndInspect,
}

/// One row of the type list.
struct TypeRow {
    id: String,
    family: String,
    part: String,
    variant: Option<String>,
    fits: bool,
    /// Rank among the types that fit (0 is the best), for ordering.
    rank: usize,
}

/// Parts in the order a publication has them.
pub(super) fn part_order(part: &str) -> usize {
    match part {
        "Cover" => 0,
        "Title page" => 1,
        "Front matter" => 2,
        BODY_PART => 3,
        "Appendix" => 5,
        "Glossary" => 6,
        "Back matter" => 7,
        "Index" => 8,
        _ => 4,
    }
}

/// File names of the paths, joined: "manual.css, manual_structure.css".
fn names(paths: &[PathBuf]) -> String {
    paths
        .iter()
        .filter_map(|p| p.file_name())
        .map(|n| n.to_string_lossy().into_owned())
        .collect::<Vec<_>>()
        .join(", ")
}

fn file_name(p: &Path) -> String {
    p.file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_else(|| p.display().to_string())
}

/// A label and a value, with the full path on hover and an Open link.
fn file_row(ui: &mut egui::Ui, value: &str, hover: &str, open: Option<&Path>, acts: &mut Vec<Act>) {
    ui.horizontal(|ui| {
        ui.add(egui::Label::new(value).truncate())
            .on_hover_text(hover);
        if let Some(p) = open {
            let r = crate::ui::link_button(ui, "Open").on_hover_text(p.display().to_string());
            crate::script::track(&format!("Open {}", file_name(p)), &r);
            if r.clicked() {
                acts.push(Act::OpenFile(p.to_path_buf()));
            }
        }
    });
}

/// A file field that fits a narrow form: the file name (the full path on
/// hover), Choose… and a clear button.
fn file_pick(ui: &mut egui::Ui, what: &str, value: &mut Option<PathBuf>) {
    let p = palette(ui.ctx());
    ui.horizontal(|ui| {
        match value.as_deref() {
            Some(v) => {
                ui.label(file_name(v))
                    .on_hover_text(v.display().to_string());
            }
            None => {
                ui.label(RichText::new("Not set").color(p.text_faint));
            }
        }
        let name = format!("Choose {what}");
        let r = crate::ui::button(ui, "Choose…").on_hover_text(&name);
        crate::script::track(&name, &r);
        if r.clicked()
            && let Some(path) = crate::script::file_dialog(|| {
                let mut d = rfd::FileDialog::new()
                    .add_filter("Stylesheets", &["xsl", "xslt", "XSL", "XSLT"])
                    .add_filter("All files", &["*"]);
                if let Some(dir) = value.as_deref().and_then(Path::parent) {
                    d = d.set_directory(dir);
                }
                d.pick_file()
            })
        {
            *value = Some(path);
        }
        if value.is_some() && crate::ui::icon_button(ui, icon::X, "Clear", None).clicked() {
            *value = None;
        }
    });
}

impl XylemApp {
    /// Opens the window for the active document; `pick` opens the type list
    /// straight away.
    pub(super) fn open_doc_setup(&mut self, pick: bool) {
        let Some(ds) = self.docs.get(self.active) else {
            return self.toast("Open a document first.", false);
        };
        let st = &mut self.doc_setup;
        st.open = true;
        if st.doc_id != Some(ds.id) {
            st.doc_id = Some(ds.id);
            st.picking = false;
            st.selected = None;
            st.editing_publish = false;
            st.like_this = None;
            st.test_on = TestOn::ThisDocument;
        }
        if pick {
            st.picking = true;
            st.selected = Some(ds.package.id());
        }
    }

    /// The publishing stylesheet setting for the active document, and
    /// whether it is the user's own (its index in their list) or the team's.
    fn active_preview(&self) -> Option<(PreviewConfig, Option<usize>)> {
        let ds = self.docs.get(self.active)?;
        let facts = crate::team::DocFacts::of_doc(ds);
        self.settings
            .preview
            .iter()
            .enumerate()
            .filter_map(|(i, p)| p.to_config().map(|c| (c, Some(i))))
            .chain(self.team.preview.iter().cloned().map(|c| (c, None)))
            .find(|(c, _)| c.applies_to(&facts))
    }

    pub(super) fn doc_setup_window(&mut self, ctx: &egui::Context) {
        if !self.doc_setup.open {
            return;
        }
        if self.docs.get(self.active).is_none() {
            self.doc_setup.open = false;
            return;
        }
        // Follow the active document.
        let active_id = self.docs[self.active].id;
        if self.doc_setup.doc_id != Some(active_id) {
            let pick = false;
            self.open_doc_setup(pick);
        }
        let mut acts = Vec::new();
        let (close, _) = crate::ui::Dialog::new("Document type and stylesheets")
            .width(600.0)
            .modeless()
            .grow()
            .show(ctx, |ui| {
                ui.set_max_width(600.0);
                egui::ScrollArea::vertical()
                    .max_height(ctx.content_rect().height() - 220.0)
                    .auto_shrink([false, true])
                    .show(ui, |ui| self.doc_setup_ui(ui, &mut acts));
            });
        if close {
            self.doc_setup.open = false;
        }
        for a in acts {
            self.doc_setup_act(a);
        }
    }

    fn doc_setup_ui(&mut self, ui: &mut egui::Ui, acts: &mut Vec<Act>) {
        let p = palette(ui.ctx());
        let ds = &self.docs[self.active];
        let pkg = ds.package.clone();
        let note = ds.type_note.clone();
        let root = ds
            .editor
            .doc
            .document_element()
            .and_then(|r| ds.editor.doc.name(r))
            .unwrap_or_default()
            .to_string();
        let has_path = ds.path.is_some();
        let grammar_ok = ds.grammar.is_some();
        let grammar_status = ds.grammar_status.clone();

        // ---- Document type
        crate::ui::section(ui, "Document type");
        crate::ui::card(ui, false, |ui| {
            ui.horizontal(|ui| {
                let title = if pkg.is_virtual() {
                    "Plain XML".to_string()
                } else {
                    pkg.doctype.title()
                };
                ui.label(
                    RichText::new(title)
                        .size(size::TITLE)
                        .strong()
                        .color(p.text),
                );
                let (badge, tone) = match note.how {
                    TypeChoice::None => ("No document type", Tone::Neutral),
                    TypeChoice::Matched => ("Matched", Tone::Success),
                    TypeChoice::Guessed => ("Best guess", Tone::Warning),
                    TypeChoice::Chosen { .. } => ("Chosen by you", Tone::Accent),
                    TypeChoice::New => ("New document", Tone::Accent),
                };
                crate::ui::badge(ui, badge, tone);
            });
            if let Some(v) = pkg.variant() {
                let r = crate::ui::muted(ui, v);
                if let Some(dir) = pkg.base_dir() {
                    r.on_hover_text(dir.display().to_string());
                }
            }
            ui.add_space(4.0);
            let others = match note.others {
                0 => String::new(),
                1 => " One other type fits this document too.".into(),
                n => format!(" {n} other types fit this document too."),
            };
            let why = match note.how {
                TypeChoice::None => format!(
                    "No document type fits <{root}>, so it is edited as plain XML: any element can go anywhere and nothing is styled. Choose a type if there should be one."
                ),
                TypeChoice::Matched => format!("Chosen because {}.{others}", note.reasons.join(" and ")),
                TypeChoice::Guessed => format!(
                    "Guessed from {}; the document does not name its schema.{others} Check that this is the right one.",
                    note.reasons.join(" and ")
                ),
                TypeChoice::Chosen { folder: true } => format!(
                    "You chose {} for this folder: each file in it gets the part of it that fits.{others}",
                    pkg.doctype.family_and_part().0
                ),
                TypeChoice::Chosen { folder: false } => {
                    format!("You chose this type for this file.{others}")
                }
                TypeChoice::New => "You chose this type when you made the document. Saving it remembers the type for the file.".into(),
            };
            ui.label(RichText::new(why).color(p.text_muted));
            ui.add_space(6.0);
            if !pkg.is_virtual() {
                let files = pkg.resolved_files();
                crate::ui::form(ui, "doc-setup-type", |f| {
                    f.row("Editing styles", |ui| {
                        let css: Vec<PathBuf> = files
                            .style
                            .iter()
                            .chain(files.structure_style.iter())
                            .cloned()
                            .collect();
                        if css.is_empty() {
                            crate::ui::muted(ui, "None (the default look)");
                        } else {
                            file_row(
                                ui,
                                &names(&css),
                                "The CSS that styles the document in Xylem",
                                css.first().map(PathBuf::as_path),
                                acts,
                            );
                        }
                    });
                    f.row("Schema", |ui| match &files.schema {
                        Some(s) => {
                            ui.horizontal(|ui| {
                                file_row(ui, &file_name(s), &grammar_status, Some(s), acts);
                                if grammar_ok {
                                    crate::ui::badge(ui, "Loaded", Tone::Success);
                                } else {
                                    crate::ui::badge(ui, "Not loaded", Tone::Danger)
                                        .on_hover_text(&grammar_status);
                                }
                            });
                        }
                        None => {
                            crate::ui::muted(ui, grammar_status.clone());
                        }
                    });
                });
            }
            if self.doc_setup.picking {
                return;
            }
            ui.add_space(6.0);
            ui.horizontal(|ui| {
                let r = crate::ui::button(ui, format!("{}  Change type…", icon::SWAP));
                crate::script::track("Change type…", &r);
                if r.clicked() {
                    acts.push(Act::StartPicking);
                }
                if note.how == TypeChoice::Guessed && has_path {
                    let r = crate::ui::button(ui, "This is right")
                        .on_hover_text("Remember this type for this file");
                    if r.clicked() {
                        acts.push(Act::KeepGuess);
                    }
                }
            });
        });
        if self.doc_setup.picking {
            ui.add_space(8.0);
            self.type_picker(ui, acts);
        }

        // ---- Publishing
        ui.add_space(14.0);
        crate::ui::section(ui, "Publishing stylesheet");
        let preview = self.active_preview();
        let editing = self.doc_setup.editing_publish || preview.is_none();
        crate::ui::card(ui, false, |ui| {
            if editing {
                self.publish_form(ui, preview.is_some(), &pkg, &root, acts);
                return;
            }
            let Some((cfg, mine)) = &preview else { return };
            ui.horizontal(|ui| {
                ui.label(RichText::new(cfg.title()).size(size::TITLE).strong());
                crate::ui::badge(
                    ui,
                    if mine.is_some() { "Yours" } else { "Team" },
                    Tone::Neutral,
                )
                .on_hover_text(if mine.is_some() {
                    "Set up by you (File > Preferences > Stylesheets)"
                } else {
                    "Set up for everyone in the team configuration"
                });
            });
            let applies = match (&cfg.doctype, &cfg.root, &cfg.schema_location) {
                (Some(d), _, _) => format!("Used for document types matching {d}."),
                (None, Some(r), _) => format!("Used for every <{r}> document."),
                (None, None, Some(s)) => format!("Used for documents that point to {s}."),
                _ => "Used for every document.".into(),
            };
            crate::ui::muted(ui, applies);
            ui.add_space(6.0);
            crate::ui::form(ui, "doc-setup-publish", |f| {
                f.row("Stylesheet", |ui| {
                    file_row(
                        ui,
                        &file_name(&cfg.stylesheet),
                        &cfg.stylesheet.display().to_string(),
                        Some(&cfg.stylesheet),
                        acts,
                    );
                });
                if let Some(h) = &cfg.html {
                    f.row("Then", |ui| {
                        file_row(
                            ui,
                            &format!("{}  (its output to HTML)", file_name(h)),
                            &h.display().to_string(),
                            Some(h),
                            acts,
                        );
                    });
                }
                if !cfg.params.is_empty() {
                    f.row("Parameters", |ui| {
                        let text = cfg
                            .param_strings()
                            .iter()
                            .map(|(k, v)| format!("{k}={v}"))
                            .collect::<Vec<_>>()
                            .join(", ");
                        ui.label(text);
                    });
                }
            });
            ui.add_space(8.0);
            ui.horizontal(|ui| {
                if crate::ui::primary_button(ui, "Preview")
                    .on_hover_text("Ctrl+Shift+F5")
                    .clicked()
                {
                    acts.push(Act::Preview(false));
                }
                let pdf = crate::ui::button(ui, format!("{}  PDF", icon::FILE_PDF)).on_hover_text(
                    "Ctrl+Alt+F5. Needs a PDF command (File > Preferences > Stylesheets).",
                );
                crate::script::track("PDF", &pdf);
                if pdf.clicked() {
                    acts.push(Act::Preview(true));
                }
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    let label = if mine.is_some() {
                        "Change…"
                    } else {
                        "Use another for me…"
                    };
                    if crate::ui::link_button(ui, label).clicked() {
                        acts.push(Act::EditPublish);
                    }
                });
            });
        });

        // ---- Improve
        if let Some((cfg, _)) = &preview
            && !editing
        {
            ui.add_space(14.0);
            crate::ui::section(ui, "Improve the stylesheet");
            crate::ui::card(ui, false, |ui| {
                ui.label(
                    RichText::new(format!(
                        "See where {} spends its time, and what could be simpler.",
                        file_name(&cfg.stylesheet)
                    ))
                    .color(p.text_muted),
                );
                ui.add_space(4.0);
                let folder_count = self
                    .doc_setup
                    .like_this
                    .as_ref()
                    .map(|(_, _, files)| files.len());
                ui.horizontal(|ui| {
                    ui.label("Run it on");
                    let folder_label = match folder_count {
                        Some(n) => format!("{n} documents in this folder"),
                        None => "Documents in this folder".into(),
                    };
                    let before = self.doc_setup.test_on;
                    ui.add_enabled_ui(has_path, |ui| {
                        crate::ui::segmented(
                            ui,
                            &mut self.doc_setup.test_on,
                            &[
                                (TestOn::ThisDocument, "This document"),
                                (TestOn::Folder, folder_label.as_str()),
                            ],
                        );
                    });
                    if before != self.doc_setup.test_on && self.doc_setup.test_on == TestOn::Folder
                    {
                        acts.push(Act::FindLikeThis);
                    }
                });
                ui.add_space(8.0);
                ui.horizontal_wrapped(|ui| {
                    let b = crate::ui::button(ui, format!("{}  Find slow spots", icon::GAUGE))
                        .on_hover_text("Times every template and function and lists the slowest");
                    crate::script::track("Find slow spots", &b);
                    if b.clicked() {
                        acts.push(Act::Time);
                    }
                    let b = crate::ui::button(ui, format!("{}  Suggest improvements", icon::MAGIC_WAND))
                        .on_hover_text("Looks for slow and needless patterns, ranked by the time spent in them; most can be fixed for you and proved to change nothing");
                    crate::script::track("Suggest improvements", &b);
                    if b.clicked() {
                        acts.push(Act::Analyze);
                    }
                    let b = crate::ui::button(ui, format!("{}  Check changes", icon::CHECKS))
                        .on_hover_text("Compares the output with the last saved or committed stylesheet, to prove an edit changed only what it should");
                    crate::script::track("Check changes", &b);
                    if b.clicked() {
                        acts.push(Act::Check);
                    }
                    let b = crate::ui::button(ui, format!("{}  Run and inspect", icon::PLAY))
                        .on_hover_text("Runs it once and shows the result (Tools > Run stylesheet)");
                    crate::script::track("Run and inspect", &b);
                    if b.clicked() {
                        acts.push(Act::RunAndInspect);
                    }
                });
            });
        }
        ui.add_space(4.0);
    }

    /// The list of document types to choose from, grouped by publication.
    fn type_picker(&mut self, ui: &mut egui::Ui, acts: &mut Vec<Act>) {
        let p = palette(ui.ctx());
        let ds = &self.docs[self.active];
        let current = ds.package.id();
        let has_path = ds.path.is_some();
        let candidates = self.registry.candidates(&ds.editor.doc, ds.path.as_deref());
        let fit_rank: BTreeMap<String, usize> = candidates
            .iter()
            .enumerate()
            .map(|(i, c)| (c.package.id(), i))
            .collect();
        let st = &mut self.doc_setup;
        let needle = st.filter.trim().to_lowercase();
        let mut rows: Vec<TypeRow> = self
            .registry
            .packages()
            .iter()
            .map(|pk| {
                let (family, part) = pk.doctype.family_and_part();
                let id = pk.id();
                let rank = fit_rank.get(&id).copied();
                TypeRow {
                    variant: pk.variant(),
                    fits: rank.is_some(),
                    rank: rank.unwrap_or(usize::MAX),
                    id,
                    family,
                    part,
                }
            })
            .filter(|r| st.show_all || r.fits)
            .filter(|r| {
                needle.is_empty()
                    || format!(
                        "{} {} {} {}",
                        r.family,
                        r.part,
                        r.variant.as_deref().unwrap_or(""),
                        r.id
                    )
                    .to_lowercase()
                    .contains(&needle)
            })
            .collect();
        // Publications whose parts fit best first, then by name; parts in
        // publication order.
        let mut family_rank: BTreeMap<String, usize> = BTreeMap::new();
        for r in &rows {
            let e = family_rank.entry(r.family.clone()).or_insert(usize::MAX);
            *e = (*e).min(r.rank);
        }
        rows.sort_by(|a, b| {
            (
                family_rank[&a.family],
                &a.family,
                part_order(&a.part),
                &a.part,
                a.rank,
            )
                .cmp(&(
                    family_rank[&b.family],
                    &b.family,
                    part_order(&b.part),
                    &b.part,
                    b.rank,
                ))
        });

        crate::ui::card(ui, false, |ui| {
            ui.horizontal(|ui| {
                crate::ui::text_field(
                    ui,
                    "Find a document type",
                    &mut st.filter,
                    "Find a type…",
                    260.0,
                );
                ui.add_space(8.0);
                let fits = candidates.len();
                let total = self.registry.packages().len();
                let fits_label = format!("Fits this document ({fits})");
                let all_label = format!("All types ({total})");
                crate::ui::segmented(
                    ui,
                    &mut st.show_all,
                    &[(false, fits_label.as_str()), (true, all_label.as_str())],
                );
            });
            ui.add_space(6.0);
            egui::Frame::new()
                .fill(p.panel)
                .stroke(egui::Stroke::new(1.0_f32, p.border))
                .corner_radius(egui::CornerRadius::same(6))
                .inner_margin(egui::Margin::same(4))
                .show(ui, |ui| {
                    egui::ScrollArea::vertical()
                        .id_salt("doc-setup-types")
                        .max_height(260.0)
                        .auto_shrink([false, true])
                        .show(ui, |ui| {
                            ui.spacing_mut().item_spacing.y = 0.0;
                            if rows.is_empty() {
                                crate::ui::empty_state(
                                    ui,
                                    icon::MAGNIFYING_GLASS,
                                    "No document types",
                                    if st.show_all {
                                        "None match what you typed."
                                    } else {
                                        "None fit this document. Show all types to choose one anyway."
                                    },
                                );
                            }
                            let mut per_family: BTreeMap<&str, usize> = BTreeMap::new();
                            for r in &rows {
                                *per_family.entry(r.family.as_str()).or_default() += 1;
                            }
                            let mut last_family = None;
                            for r in &rows {
                                // A type that is a whole publication on its
                                // own is one row, not a group.
                                let alone = per_family[r.family.as_str()] == 1 && r.part == BODY_PART;
                                if alone {
                                    last_family = None;
                                } else if last_family != Some(&r.family) {
                                    if last_family.is_some() {
                                        ui.add_space(6.0);
                                    }
                                    ui.add_space(2.0);
                                    ui.label(
                                        RichText::new(&r.family)
                                            .size(size::SMALL)
                                            .strong()
                                            .color(p.text_muted),
                                    );
                                    ui.add_space(2.0);
                                    last_family = Some(&r.family);
                                }
                                let selected = st.selected.as_deref() == Some(r.id.as_str());
                                let is_current = r.id == current;
                                let mut detail = r.variant.clone().unwrap_or_default();
                                if is_current {
                                    detail = if detail.is_empty() {
                                        "current".into()
                                    } else {
                                        format!("{detail} · current")
                                    };
                                } else if r.rank == 0 && !st.show_all {
                                    detail = if detail.is_empty() {
                                        "best fit".into()
                                    } else {
                                        format!("{detail} · best fit")
                                    };
                                }
                                let glyph = if is_current { icon::CHECK } else { icon::FILE_TEXT };
                                let row = crate::ui::list_row(
                                    ui,
                                    crate::ui::Row {
                                        indent: if alone { 0.0 } else { 8.0 },
                                        icon: Some((
                                            glyph,
                                            if is_current { p.accent } else if r.fits { p.text_muted } else { p.text_faint },
                                        )),
                                        text: if alone { &r.family } else { &r.part },
                                        detail: Some(&detail),
                                        selected,
                                        ..Default::default()
                                    },
                                );
                                crate::script::track(&format!("{} · {}", r.family, r.part), &row.response);
                                crate::script::track(&r.id, &row.response);
                                if row.response.clicked() {
                                    st.selected = Some(r.id.clone());
                                }
                                if row.response.double_clicked() {
                                    acts.push(Act::UseType(r.id.clone()));
                                }
                            }
                        });
                });
            ui.add_space(8.0);
            ui.horizontal(|ui| {
                if has_path {
                    ui.label("Remember for");
                    crate::ui::segmented(
                        ui,
                        &mut st.for_folder,
                        &[(false, "This file"), (true, "Every file in this folder")],
                    );
                } else {
                    crate::ui::muted(ui, "Saving the document remembers the type for it.");
                }
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    let chosen = st.selected.clone().filter(|s| *s != current);
                    let r = ui
                        .add_enabled_ui(chosen.is_some(), |ui| {
                            crate::ui::primary_button(ui, "Use this type")
                        })
                        .inner;
                    if r.clicked()
                        && let Some(id) = chosen
                    {
                        acts.push(Act::UseType(id));
                    }
                    if crate::ui::button(ui, "Cancel").clicked() {
                        acts.push(Act::StopPicking);
                    }
                });
            });
        });
    }

    /// Choosing the publishing stylesheet.
    fn publish_form(
        &mut self,
        ui: &mut egui::Ui,
        has_one: bool,
        pkg: &DoctypePackage,
        root: &str,
        acts: &mut Vec<Act>,
    ) {
        let p = palette(ui.ctx());
        if !has_one {
            ui.label(
                RichText::new("No publishing stylesheet is set up for this document yet.").strong(),
            );
            ui.label(
                RichText::new(
                    "Choose the stylesheet that publishes it. If it makes XSL-FO, add the stylesheet that turns FO into HTML so Preview can show a page.",
                )
                .color(p.text_muted),
            );
            ui.add_space(6.0);
        }
        let st = &mut self.doc_setup;
        let root_label = format!("Every <{root}> document");
        crate::ui::form(ui, "doc-setup-publish-form", |f| {
            f.row("Stylesheet", |ui| {
                file_pick(ui, "the publishing stylesheet", &mut st.form_stylesheet)
            });
            f.row("Then (optional)", |ui| {
                file_pick(ui, "the FO-to-HTML stylesheet", &mut st.form_html)
            });
            f.row("Parameters", |ui| {
                crate::ui::text_field(
                    ui,
                    "Publishing parameters",
                    &mut st.form_params,
                    "name=value, name=value",
                    300.0,
                )
            });
        });
        ui.add_space(6.0);
        crate::ui::form(ui, "doc-setup-publish-scope", |f| {
            f.row("Use it for", |ui| {
                ui.vertical(|ui| {
                    if pkg.is_virtual() {
                        st.form_scope = Scope::Root;
                        ui.label(root_label.as_str());
                        return;
                    }
                    let (family, part) = pkg.doctype.family_and_part();
                    let options = [
                        (
                            Scope::ThisType,
                            if part == BODY_PART {
                                format!("{family} documents")
                            } else {
                                format!("{family} · {part} documents")
                            },
                        ),
                        (
                            Scope::Family,
                            format!("Every part of {family} (cover, front matter, body…)"),
                        ),
                        (Scope::Root, root_label.clone()),
                    ];
                    for (value, label) in options {
                        let r = ui.radio_value(&mut st.form_scope, value, label.as_str());
                        crate::script::track(&label, &r);
                    }
                });
            });
        });
        ui.add_space(8.0);
        ui.horizontal(|ui| {
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                let ok = st.form_stylesheet.is_some();
                let r = ui
                    .add_enabled_ui(ok, |ui| crate::ui::primary_button(ui, "Save and preview"))
                    .inner;
                if r.clicked() {
                    acts.push(Act::SavePublish);
                }
                if has_one && crate::ui::button(ui, "Cancel").clicked() {
                    acts.push(Act::CancelPublish);
                }
            });
        });
    }

    fn doc_setup_act(&mut self, act: Act) {
        match act {
            Act::StartPicking => {
                let id = self.docs[self.active].package.id();
                let st = &mut self.doc_setup;
                st.picking = true;
                st.selected = Some(id);
            }
            Act::StopPicking => self.doc_setup.picking = false,
            Act::UseType(id) => {
                let folder = self.doc_setup.for_folder;
                self.use_doc_type(&id, folder);
                self.doc_setup.picking = false;
            }
            Act::KeepGuess => {
                let id = self.docs[self.active].package.id();
                self.use_doc_type(&id, false);
            }
            Act::OpenFile(p) => self.open_any(&p),
            Act::Preview(pdf) => self.publication_preview(pdf),
            Act::EditPublish => {
                let mine = self.active_preview();
                let st = &mut self.doc_setup;
                st.editing_publish = true;
                if let Some((cfg, _)) = mine {
                    st.form_stylesheet = Some(cfg.stylesheet.clone());
                    st.form_html = cfg.html.clone();
                    st.form_params = cfg
                        .param_strings()
                        .iter()
                        .map(|(k, v)| format!("{k}={v}"))
                        .collect::<Vec<_>>()
                        .join(", ");
                }
            }
            Act::CancelPublish => self.doc_setup.editing_publish = false,
            Act::SavePublish => self.save_publish(),
            Act::FindLikeThis => self.find_like_this(),
            Act::Time => self.improve(Improve::Time),
            Act::Analyze => self.improve(Improve::Analyze),
            Act::Check => self.improve(Improve::Check),
            Act::RunAndInspect => {
                if let Some((cfg, _)) = self.active_preview() {
                    let input = self.docs[self.active].path.clone();
                    let params = cfg
                        .param_strings()
                        .iter()
                        .map(|(k, v)| format!("{k}={v}"))
                        .collect::<Vec<_>>()
                        .join(", ");
                    self.open_run_with(&cfg.stylesheet, input.as_deref(), &params);
                }
            }
        }
    }

    /// Opens a file: XML (stylesheets and schemas included) in Xylem,
    /// anything else with the system's program for it.
    fn open_any(&mut self, path: &Path) {
        let xml = path.extension().and_then(|e| e.to_str()).is_some_and(|e| {
            ["xsl", "xslt", "xsd", "xml", "dtd"].contains(&e.to_ascii_lowercase().as_str())
        });
        if xml
            && !path
                .extension()
                .is_some_and(|e| e.eq_ignore_ascii_case("dtd"))
        {
            self.open_path(path.to_path_buf());
        } else if let Err(e) = crate::html_export::open_in_browser(path) {
            self.toast(format!("Can't open {}: {e}", path.display()), true);
        }
    }

    /// Switches the active document to the package `id`, remembers the
    /// choice for its file (or folder), and switches the other open
    /// documents the choice covers.
    pub(super) fn use_doc_type(&mut self, id: &str, folder: bool) {
        let Some(pkg) = self.registry.get(id).cloned() else {
            return self.toast(format!("No document type {id} is loaded."), true);
        };
        let pkg = Arc::new(pkg);
        let path = self.docs[self.active].path.clone();
        let target = match (&path, folder) {
            (Some(p), true) => p.parent().map(Path::to_path_buf),
            (Some(p), false) => Some(p.clone()),
            (None, _) => None,
        };
        if let Some(t) = &target {
            self.settings.remember_doctype(t, &pkg.id(), folder);
        }
        // The open documents in the folder get the part of the publication
        // they fit.
        if folder && let Some(dir) = &target {
            for i in 0..self.docs.len() {
                let in_dir =
                    self.docs[i].path.as_deref().and_then(Path::parent) == Some(dir.as_path());
                if i == self.active || !in_dir {
                    continue;
                }
                let (p, note) =
                    self.pick_package(&self.docs[i].editor.doc, self.docs[i].path.as_deref());
                let ds = &mut self.docs[i];
                if p.id() != ds.package.id() {
                    ds.set_package(p, &self.catalog, &self.team.schema);
                }
                ds.type_note = note;
            }
        }
        // This document gets exactly the type picked; when the folder rule
        // would give it another part, the file remembers its own.
        let ds = &self.docs[self.active];
        if folder
            && let Some(p) = &path
            && self.pick_package(&ds.editor.doc, Some(p)).0.id() != pkg.id()
        {
            self.settings.remember_doctype(p, &pkg.id(), false);
        }
        let others = self.docs[self.active].type_note.others;
        let ds = &mut self.docs[self.active];
        ds.set_package(pkg.clone(), &self.catalog, &self.team.schema);
        ds.type_note = crate::doc::TypeNote {
            how: if target.is_some() {
                TypeChoice::Chosen { folder }
            } else {
                TypeChoice::New
            },
            others,
            ..Default::default()
        };
        self.toast(
            match (&target, folder) {
                (Some(_), true) => format!(
                    "Files in this folder are now {} documents.",
                    pkg.doctype.family_and_part().0
                ),
                (Some(_), false) => format!("{} is now used for this file.", pkg.doctype.title()),
                (None, _) => format!("Now editing as {}.", pkg.doctype.title()),
            },
            false,
        );
    }

    /// Saves the publishing form as the user's own setting, first in their
    /// list so it wins, and previews.
    fn save_publish(&mut self) {
        let Some(ds) = self.docs.get(self.active) else {
            return;
        };
        let pkg = ds.package.clone();
        let root = ds
            .editor
            .doc
            .document_element()
            .and_then(|r| ds.editor.doc.name(r))
            .unwrap_or_default()
            .to_string();
        let st = &mut self.doc_setup;
        let Some(stylesheet) = st.form_stylesheet.clone() else {
            return;
        };
        let (name, doctype, root) = match st.form_scope {
            _ if pkg.is_virtual() => (format!("<{root}> documents"), String::new(), root),
            Scope::ThisType => (pkg.doctype.title(), pkg.doctype.name.clone(), String::new()),
            Scope::Family => {
                let (family, _) = pkg.doctype.family_and_part();
                (
                    family,
                    format!("{}*", pkg.doctype.family_prefix()),
                    String::new(),
                )
            }
            Scope::Root => (format!("<{root}> documents"), String::new(), root),
        };
        let preview = UserPreview {
            name,
            root,
            schema_location: String::new(),
            doctype,
            stylesheet: Some(stylesheet),
            html: st.form_html.clone(),
            params: st.form_params.clone(),
        };
        // Replace the user's own setting this one would shadow exactly.
        self.settings.preview.retain(|p| {
            !(p.doctype == preview.doctype
                && p.root == preview.root
                && p.schema_location.is_empty())
        });
        self.settings.preview.insert(0, preview);
        self.doc_setup.editing_publish = false;
        self.publication_preview(false);
    }

    /// Finds the documents in the active document's folder that its
    /// publishing stylesheet also publishes (every part of a publication,
    /// when the stylesheet is set up for all of them), to time and analyse
    /// the stylesheet on more than one.
    fn find_like_this(&mut self) {
        let Some((cfg, _)) = self.active_preview() else {
            return;
        };
        let ds = &self.docs[self.active];
        let Some(dir) = ds
            .path
            .as_deref()
            .and_then(Path::parent)
            .map(Path::to_path_buf)
        else {
            return;
        };
        let key = cfg.stylesheet.display().to_string();
        if self
            .doc_setup
            .like_this
            .as_ref()
            .is_some_and(|(d, k, _)| *d == dir && *k == key)
        {
            return;
        }
        let me = ds.path.clone();
        let mut files: Vec<PathBuf> = std::fs::read_dir(&dir)
            .map(|rd| {
                rd.filter_map(|e| e.ok().map(|e| e.path()))
                    .filter(|p| {
                        p.extension()
                            .and_then(|e| e.to_str())
                            .is_some_and(|e| e.eq_ignore_ascii_case("xml"))
                    })
                    .take(MAX_FOLDER_SCAN)
                    .collect()
            })
            .unwrap_or_default();
        files.sort();
        let mut like: Vec<PathBuf> = me.clone().into_iter().collect();
        for f in files {
            if like.len() >= MAX_FOLDER_TESTS {
                break;
            }
            if Some(&f) == me.as_ref() {
                continue;
            }
            let Ok(text) = std::fs::read_to_string(&f) else {
                continue;
            };
            let Ok(doc) = xylem_dom::Document::from_str(&text) else {
                continue;
            };
            let (pkg, _) = self.pick_package(&doc, Some(&f));
            let mut facts = crate::team::DocFacts::of(&doc, Some(&f));
            if !pkg.is_virtual() {
                facts.doctype = vec![pkg.doctype.name.clone(), pkg.id()];
            }
            if cfg.applies_to(&facts) {
                like.push(f);
            }
        }
        self.doc_setup.like_this = Some((dir, key, like));
    }

    /// Writes a test suite for the stylesheet with this document (or the
    /// documents like it) and opens Check stylesheet output on it.
    fn improve(&mut self, what: Improve) {
        let Some((cfg, _)) = self.active_preview() else {
            return;
        };
        let ds = &self.docs[self.active];
        let quick = crate::settings::config_dir()
            .unwrap_or_else(std::env::temp_dir)
            .join("stylesheet-check")
            .join("quick");
        if let Err(e) = std::fs::create_dir_all(&quick) {
            return self.toast(format!("Can't write the test list: {e}"), true);
        }
        let stem = ds
            .path
            .as_deref()
            .and_then(Path::file_stem)
            .map(|s| s.to_string_lossy().into_owned())
            .unwrap_or_else(|| "untitled".into());
        // The document as it is in the editor: unsaved edits are tested too.
        let this = if ds.path.is_none() || ds.is_dirty() {
            let copy = quick.join(format!("{stem}.xml"));
            if let Err(e) = std::fs::write(&copy, super::stylesheet_issues::editor_bytes(ds)) {
                return self.toast(format!("Can't write {}: {e}", copy.display()), true);
            }
            copy
        } else {
            ds.path.clone().unwrap_or_default()
        };
        let mut inputs = vec![this];
        if self.doc_setup.test_on == TestOn::Folder {
            self.find_like_this();
            if let Some((_, _, files)) = &self.doc_setup.like_this {
                let me = self.docs[self.active].path.as_ref();
                inputs.extend(files.iter().filter(|f| Some(*f) != me).cloned());
            }
        }
        let mut suite = toml::Table::new();
        suite.insert(
            "stylesheet".into(),
            toml::Value::String(cfg.stylesheet.display().to_string()),
        );
        if !cfg.params.is_empty() {
            suite.insert(
                "params".into(),
                toml::Value::Table(cfg.params.clone().into_iter().collect()),
            );
        }
        let tests = inputs
            .iter()
            .map(|p| {
                let mut t = toml::Table::new();
                t.insert("name".into(), toml::Value::String(file_name(p)));
                t.insert("input".into(), toml::Value::String(p.display().to_string()));
                toml::Value::Table(t)
            })
            .collect();
        suite.insert("test".into(), toml::Value::Array(tests));
        let suite_path = quick.join(format!(
            "{}.toml",
            cfg.stylesheet
                .file_stem()
                .map(|s| s.to_string_lossy().into_owned())
                .unwrap_or_else(|| "stylesheet".into())
        ));
        let text = format!(
            "# Written by Document type and stylesheets for a quick look at this\n\
             # stylesheet. Make your own suite (Check stylesheet output > New suite)\n\
             # to keep a set of tests with saved outputs.\n{}",
            toml::to_string(&suite).unwrap_or_default()
        );
        if let Err(e) = std::fs::write(&suite_path, text) {
            return self.toast(format!("Can't write {}: {e}", suite_path.display()), true);
        }
        self.check_stylesheet_with(&suite_path, &cfg.stylesheet, what);
    }
}

/// What the Improve buttons start.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Improve {
    Time,
    Analyze,
    Check,
}

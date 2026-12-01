//! Persistent user settings.

use crate::doc::View;
use serde::{Deserialize, Serialize};
use std::path::PathBuf;

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    pub recent_files: Vec<PathBuf>,
    /// Folders scanned for doctype packages.
    pub package_dirs: Vec<PathBuf>,
    /// Catalog (catalog.toml or OASIS XML) used to resolve schema URLs.
    pub catalog: Option<PathBuf>,
    /// Folder holding S1000D schemas, one sub-folder per issue.
    pub s1000d_schema_root: Option<PathBuf>,
    /// BREX data module used by "Check BREX".
    pub brex: Option<PathBuf>,
    /// Folder with Hunspell `.aff`/`.dic` files.
    pub dictionary_dir: Option<PathBuf>,
    pub dictionary_lang: String,
    pub spell_check: bool,
    pub zoom: f32,
    pub dark_mode: Option<bool>,
    pub default_view: View,
    pub show_structure: bool,
    pub show_elements: bool,
    pub show_attributes: bool,
    pub show_issues: bool,
    pub auto_validate: bool,
    pub tab_size: usize,
    /// Reopen the documents that were open when Xylem last closed.
    pub restore_session: bool,
    pub last_session: Vec<PathBuf>,
    /// Seconds between autosaves of unsaved work (0 turns it off).
    pub autosave_seconds: u32,
    /// Folder and file pattern last used by Find in files.
    pub find_files_folder: Option<PathBuf>,
    pub find_files_pattern: String,
    /// The folder last shown in the Project tab.
    pub project_dir: Option<PathBuf>,
    /// Name recorded on tracked changes and comments; empty means the
    /// login name.
    pub review_author: String,
    /// Test suite last used by Check stylesheet output.
    pub stylesheet_suite: Option<PathBuf>,
    /// Tools > Run stylesheet: the stylesheet, document and parameters last used.
    pub run_stylesheet: Option<String>,
    pub run_input: Option<String>,
    pub run_params: String,
    /// Program that runs stylesheets (Preferences, or the Check stylesheet
    /// window's Engine field); used before the team's.
    pub xslt_host: Option<PathBuf>,
    /// A second engine Check stylesheet output also runs, to report any
    /// test whose output differs between the two engines.
    pub xslt_reference: Option<PathBuf>,
    /// Command that turns HTML into PDF, such as `weasyprint {input}
    /// {output}`; used before the team's. Empty means none.
    pub pdf_command: String,
    /// The user's own publication previews, tried before the team's.
    pub preview: Vec<UserPreview>,
    /// Document types the user chose for files and folders, used before
    /// Xylem's own matching.
    pub doctype_choices: Vec<DoctypeChoice>,
    /// The user's own schema locations: a URL (or its start) and the local
    /// file or folder to read instead. Used before the team's.
    pub schema_locations: Vec<(String, PathBuf)>,
}

/// A publication preview set up in Preferences.
#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct UserPreview {
    pub name: String,
    /// Document element it applies to; any when empty.
    pub root: String,
    /// Glob against the file name of the schema the document points to.
    pub schema_location: String,
    /// Glob against the document type's name (or package folder); any
    /// when empty.
    pub doctype: String,
    pub stylesheet: Option<PathBuf>,
    pub html: Option<PathBuf>,
    /// Parameters as `name=value`, separated by commas or new lines.
    pub params: String,
}

impl UserPreview {
    /// As a preview configuration, once it names a stylesheet.
    pub fn to_config(&self) -> Option<crate::team::PreviewConfig> {
        let opt = |s: &str| Some(s.trim().to_string()).filter(|s| !s.is_empty());
        Some(crate::team::PreviewConfig {
            name: opt(&self.name),
            root: opt(&self.root),
            schema_location: opt(&self.schema_location),
            file_name: None,
            doctype: opt(&self.doctype),
            stylesheet: self.stylesheet.clone()?,
            html: self.html.clone(),
            params: self
                .params
                .split([',', '\n'])
                .filter_map(|pair| {
                    let (k, v) = pair.split_once('=')?;
                    let k = k.trim();
                    (!k.is_empty())
                        .then(|| (k.to_string(), toml::Value::String(v.trim().to_string())))
                })
                .collect(),
        })
    }
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            recent_files: Vec::new(),
            package_dirs: default_package_dirs(),
            catalog: None,
            s1000d_schema_root: None,
            brex: None,
            dictionary_dir: None,
            dictionary_lang: "en_US".into(),
            spell_check: true,
            zoom: 1.0,
            dark_mode: None,
            default_view: View::TagsOn,
            show_structure: true,
            show_elements: true,
            show_attributes: true,
            show_issues: true,
            auto_validate: true,
            tab_size: 2,
            restore_session: true,
            last_session: Vec::new(),
            autosave_seconds: 60,
            find_files_folder: None,
            find_files_pattern: crate::find_files::DEFAULT_PATTERN.into(),
            project_dir: None,
            review_author: String::new(),
            stylesheet_suite: None,
            run_stylesheet: None,
            run_input: None,
            run_params: String::new(),
            xslt_host: None,
            xslt_reference: None,
            pdf_command: String::new(),
            preview: Vec::new(),
            doctype_choices: Vec::new(),
            schema_locations: Vec::new(),
        }
    }
}

/// A document type the user chose for a file, or for every file in a
/// folder (and the folders in it).
#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct DoctypeChoice {
    pub path: PathBuf,
    /// The package's id (its folder name).
    pub package: String,
    pub folder: bool,
}

/// Paths compared the way the file system does: case-insensitively on
/// Windows, and with either slash.
fn path_key(p: &std::path::Path) -> String {
    let s = p.to_string_lossy().replace('\\', "/");
    let s = s.trim_end_matches('/').to_string();
    if cfg!(windows) { s.to_lowercase() } else { s }
}

/// `<config dir>/xylem/doctypes`, plus `doctypes` next to the executable.
pub fn default_package_dirs() -> Vec<PathBuf> {
    let mut v = Vec::new();
    if let Some(d) = config_dir() {
        v.push(d.join("doctypes"));
    }
    if let Ok(exe) = std::env::current_exe()
        && let Some(dir) = exe.parent()
    {
        v.push(dir.join("doctypes"));
    }
    v
}

pub fn config_dir() -> Option<PathBuf> {
    // XYLEM_CONFIG_DIR replaces the whole folder (portable installs, tests).
    if let Some(dir) = std::env::var_os("XYLEM_CONFIG_DIR") {
        return Some(PathBuf::from(dir));
    }
    let base = if cfg!(windows) {
        std::env::var_os("APPDATA").map(PathBuf::from)
    } else if cfg!(target_os = "macos") {
        std::env::var_os("HOME").map(|h| PathBuf::from(h).join("Library/Application Support"))
    } else {
        std::env::var_os("XDG_CONFIG_HOME")
            .map(PathBuf::from)
            .or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".config")))
    };
    base.map(|b| b.join("Xylem"))
}

impl Settings {
    /// The author for tracked changes and comments.
    pub fn author(&self) -> String {
        match self.review_author.trim() {
            "" => crate::review::os_user_name(),
            name => name.to_string(),
        }
    }

    /// The document type chosen for `file`: one chosen for the file
    /// itself, else for the nearest folder above it.
    pub fn chosen_doctype(&self, file: &std::path::Path) -> Option<&DoctypeChoice> {
        let key = path_key(file);
        self.doctype_choices
            .iter()
            .find(|c| !c.folder && path_key(&c.path) == key)
            .or_else(|| {
                self.doctype_choices
                    .iter()
                    .filter(|c| c.folder && key.starts_with(&(path_key(&c.path) + "/")))
                    .max_by_key(|c| path_key(&c.path).len())
            })
    }

    /// Remembers `package` for `path` (a file, or a folder when `folder`),
    /// replacing an earlier choice for it. Choosing for a folder forgets
    /// the choices for single files in it, which it now covers.
    pub fn remember_doctype(&mut self, path: &std::path::Path, package: &str, folder: bool) {
        let key = path_key(path);
        self.doctype_choices.retain(|c| {
            let k = path_key(&c.path);
            !(k == key || (folder && !c.folder && k.starts_with(&(key.clone() + "/"))))
        });
        self.doctype_choices.push(DoctypeChoice {
            path: path.to_path_buf(),
            package: package.to_string(),
            folder,
        });
    }

    pub fn add_recent(&mut self, p: PathBuf) {
        self.recent_files.retain(|r| r != &p);
        self.recent_files.insert(0, p);
        self.recent_files.truncate(15);
    }
}

#[cfg(test)]
mod user_preview_tests {
    use super::*;

    #[test]
    fn a_user_preview_becomes_a_preview_configuration() {
        let mut p = UserPreview {
            root: " publication ".into(),
            params: "mode=html, pageCount = 0\nempty=".into(),
            ..Default::default()
        };
        assert!(p.to_config().is_none(), "needs a stylesheet");
        p.stylesheet = Some("top.xsl".into());
        let c = p.to_config().unwrap();
        assert_eq!(c.root.as_deref(), Some("publication"));
        assert!(c.name.is_none());
        let params = c.param_strings();
        assert_eq!(params["mode"], "html");
        assert_eq!(params["pageCount"], "0");
        assert_eq!(params["empty"], "");
    }

    #[test]
    fn a_file_choice_beats_the_folder_choice_and_the_nearest_folder_wins() {
        let mut s = Settings::default();
        let root = std::path::Path::new("/pubs");
        s.remember_doctype(root, "Manual", true);
        s.remember_doctype(&root.join("covers"), "Manual-Cover", true);
        s.remember_doctype(&root.join("covers/odd.xml"), "Manual-Front", false);
        fn pick(s: &Settings, p: &str) -> Option<String> {
            s.chosen_doctype(std::path::Path::new(p))
                .map(|c| c.package.clone())
        }
        assert_eq!(pick(&s, "/pubs/ch1.xml").as_deref(), Some("Manual"));
        assert_eq!(
            pick(&s, "/pubs/covers/c.xml").as_deref(),
            Some("Manual-Cover")
        );
        assert_eq!(
            pick(&s, "/pubs/covers/odd.xml").as_deref(),
            Some("Manual-Front")
        );
        assert_eq!(pick(&s, "/other/a.xml"), None);
        // /pubsx is not inside /pubs.
        assert_eq!(pick(&s, "/pubsx/a.xml"), None);
        // Choosing for the covers folder again forgets the single file in it.
        s.remember_doctype(&root.join("covers"), "Manual-Cover", true);
        assert_eq!(
            pick(&s, "/pubs/covers/odd.xml").as_deref(),
            Some("Manual-Cover")
        );
        assert_eq!(s.doctype_choices.len(), 2);
    }
}

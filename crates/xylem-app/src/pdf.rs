//! HTML to PDF through a program the user or team chooses.
//!
//! Xylem does not make PDFs itself. A program that understands print CSS
//! (CSS Paged Media: `@page` size and margins, running headers, page
//! counters), such as WeasyPrint, does, and Xylem runs it with a command
//! template like `weasyprint {input} {output}`: `{input}` is the HTML file,
//! `{output}` the PDF to write. Words are split on spaces; double quotes keep
//! a word with spaces together. No shell is involved, so the paths reach the
//! program as single arguments whatever they contain.

use std::io::Read;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

/// Long documents with many images can take a while; anything slower than
/// this is taken to be stuck.
pub const TIMEOUT: Duration = Duration::from_secs(5 * 60);

/// How much of the program's error output a message shows.
const ERROR_LINES: usize = 8;
const ERROR_CHARS: usize = 800;

/// Where to set a command up, for messages.
pub const HOW_TO_SET_UP: &str = "Set one in File > Preferences > Stylesheets (PDF command), or for \
     everyone with `pdf_command` in the team configuration, for example \
     `weasyprint {input} {output}`.";

/// The command to use: the user's setting, then the team's, then
/// `XYLEM_PDF_COMMAND`. Blank values count as unset.
pub fn configured_command(user: &str, team: Option<&str>) -> Option<String> {
    let set = |s: &str| Some(s.trim().to_string()).filter(|s| !s.is_empty());
    set(user).or_else(|| team.and_then(set)).or_else(|| {
        std::env::var("XYLEM_PDF_COMMAND")
            .ok()
            .and_then(|s| set(&s))
    })
}

/// Splits a command template into words. Double quotes group words and are
/// removed; `""` is an empty word. Backslashes are ordinary characters, as
/// Windows paths need.
pub fn split_words(template: &str) -> Vec<String> {
    let mut words = Vec::new();
    let mut word = String::new();
    let mut in_word = false;
    let mut quoted = false;
    for c in template.chars() {
        match c {
            '"' => {
                quoted = !quoted;
                in_word = true;
            }
            c if c.is_whitespace() && !quoted => {
                if in_word {
                    words.push(std::mem::take(&mut word));
                    in_word = false;
                }
            }
            c => {
                word.push(c);
                in_word = true;
            }
        }
    }
    if in_word {
        words.push(word);
    }
    words
}

/// The program and its arguments for one run, placeholders filled in.
pub fn command_line(
    template: &str,
    input: &Path,
    output: &Path,
) -> Result<(String, Vec<String>), String> {
    if !template.contains("{input}") || !template.contains("{output}") {
        return Err(format!(
            "The PDF command `{template}` needs both {{input}} (the HTML file) and \
             {{output}} (the PDF to write)."
        ));
    }
    let input = input.to_string_lossy();
    let output = output.to_string_lossy();
    let mut words = split_words(template)
        .into_iter()
        .map(|w| w.replace("{input}", &input).replace("{output}", &output));
    let program = words
        .next()
        .filter(|p| !p.is_empty())
        .ok_or_else(|| "The PDF command is empty.".to_string())?;
    Ok((program, words.collect()))
}

/// The template with a relative program path that names a folder (`tools/x`,
/// not a bare `weasyprint` found on PATH) made relative to `base`, the team
/// configuration's folder.
pub fn resolve_program(template: &str, base: &Path) -> String {
    let start = template.len() - template.trim_start().len();
    let rest = &template[start..];
    let mut quoted = false;
    let end = rest
        .char_indices()
        .find(|&(_, c)| {
            if c == '"' {
                quoted = !quoted;
            }
            c.is_whitespace() && !quoted
        })
        .map_or(rest.len(), |(i, _)| i);
    let program = rest[..end].replace('"', "");
    if !program.contains(['/', '\\']) || Path::new(&program).is_absolute() {
        return template.to_string();
    }
    let joined: PathBuf = base.join(&program);
    format!("\"{}\"{}", joined.display(), &rest[end..])
}

/// Runs `template` to turn `html` into `pdf`. Succeeds once the program
/// exits cleanly and has written a non-empty file.
pub fn make_pdf(template: &str, html: &Path, pdf: &Path) -> Result<(), String> {
    make_pdf_within(template, html, pdf, TIMEOUT)
}

fn make_pdf_within(template: &str, html: &Path, pdf: &Path, limit: Duration) -> Result<(), String> {
    let (program, args) = command_line(template, html, pdf)?;
    // A file left by an earlier run must not pass for this run's output.
    if pdf.exists() {
        std::fs::remove_file(pdf).map_err(|e| {
            format!(
                "Could not replace {} ({e}); it is probably open in a PDF viewer. Close it and try again.",
                pdf.display()
            )
        })?;
    }
    let mut cmd = Command::new(&program);
    cmd.args(&args)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::piped());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        cmd.creation_flags(CREATE_NO_WINDOW);
    }
    let mut child = cmd
        .spawn()
        .map_err(|e| format!("Could not run the PDF program `{program}`: {e}. {HOW_TO_SET_UP}"))?;
    // Read the error output on the side, so a chatty program cannot fill
    // the pipe and stall while we wait for it.
    let mut stderr = child.stderr.take();
    let reader = std::thread::spawn(move || {
        let mut buf = Vec::new();
        if let Some(s) = &mut stderr {
            let _ = s.read_to_end(&mut buf);
        }
        buf
    });
    let started = Instant::now();
    let status = loop {
        match child.try_wait() {
            Ok(Some(status)) => break status,
            Ok(None) if started.elapsed() >= limit => {
                let _ = child.kill();
                let _ = child.wait();
                return Err(format!(
                    "The PDF program `{program}` did not finish within {} s and was stopped.",
                    limit.as_secs()
                ));
            }
            Ok(None) => std::thread::sleep(Duration::from_millis(100)),
            Err(e) => return Err(format!("The PDF program `{program}`: {e}")),
        }
    };
    let errors = readable(&String::from_utf8_lossy(&reader.join().unwrap_or_default()));
    if !status.success() {
        let code = status
            .code()
            .map_or_else(|| "was stopped".to_string(), |c| format!("exited with {c}"));
        return Err(if errors.is_empty() {
            format!("The PDF program `{program}` {code}.")
        } else {
            format!("The PDF program `{program}` {code}: {errors}")
        });
    }
    match std::fs::metadata(pdf) {
        Ok(m) if m.len() > 0 => Ok(()),
        _ => Err(format!(
            "The PDF program `{program}` finished but did not write {}.{}",
            pdf.display(),
            if errors.is_empty() {
                String::new()
            } else {
                format!(" It said: {errors}")
            }
        )),
    }
}

/// The last few lines of a program's error output, short enough for a
/// message.
fn readable(text: &str) -> String {
    let lines: Vec<&str> = text.lines().filter(|l| !l.trim().is_empty()).collect();
    let tail = lines[lines.len().saturating_sub(ERROR_LINES)..].join("\n");
    if tail.chars().count() > ERROR_CHARS {
        let skip = tail.chars().count() - ERROR_CHARS;
        format!("…{}", tail.chars().skip(skip).collect::<String>())
    } else {
        tail
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn words_split_on_spaces_and_quotes_group_them() {
        assert_eq!(
            split_words("weasyprint  {input} {output}"),
            ["weasyprint", "{input}", "{output}"]
        );
        assert_eq!(
            split_words(r#""C:\Program Files\pdf\pdf.exe" -o "{output}" "{input}" "" x"y z""#),
            [
                r"C:\Program Files\pdf\pdf.exe",
                "-o",
                "{output}",
                "{input}",
                "",
                "xy z"
            ]
        );
        assert!(split_words("   ").is_empty());
    }

    #[test]
    fn placeholders_are_filled_inside_words() {
        let (program, args) = command_line(
            r#"prince "--output={output}" {input}"#,
            Path::new("/tmp/a b/doc.html"),
            Path::new("/tmp/a b/doc.pdf"),
        )
        .unwrap();
        assert_eq!(program, "prince");
        assert_eq!(args, ["--output=/tmp/a b/doc.pdf", "/tmp/a b/doc.html"]);
        assert!(command_line("weasyprint {input}", Path::new("a"), Path::new("b")).is_err());
        assert!(command_line("{input}{output}", Path::new(""), Path::new("")).is_err());
    }

    #[test]
    fn only_relative_programs_with_a_folder_resolve_against_the_team_folder() {
        let base = Path::new("shared");
        assert_eq!(
            resolve_program("weasyprint {input} {output}", base),
            "weasyprint {input} {output}"
        );
        assert_eq!(
            resolve_program(r#""tools/pdf maker/run" {input} {output}"#, base),
            format!(
                "\"{}\" {{input}} {{output}}",
                base.join("tools/pdf maker/run").display()
            )
        );
        let abs = std::env::temp_dir().join("pdf");
        let t = format!("\"{}\" {{input}} {{output}}", abs.display());
        assert_eq!(resolve_program(&t, base), t);
    }

    #[test]
    fn the_configured_command_skips_blank_settings() {
        assert_eq!(
            configured_command("  ", Some("team {input} {output}")).as_deref(),
            Some("team {input} {output}")
        );
        assert_eq!(
            configured_command(" mine {input} {output} ", Some("team")).as_deref(),
            Some("mine {input} {output}")
        );
    }

    fn copy_command() -> &'static str {
        if cfg!(windows) {
            "cmd /c copy {input} {output}"
        } else {
            "cp {input} {output}"
        }
    }

    fn scratch(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("xylem-pdf-{name}-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn a_command_that_writes_the_file_succeeds() {
        let dir = scratch("ok");
        let html = dir.join("doc.html");
        let pdf = dir.join("doc.pdf");
        std::fs::write(&html, "<p>page</p>").unwrap();
        make_pdf(copy_command(), &html, &pdf).unwrap();
        assert_eq!(std::fs::read_to_string(&pdf).unwrap(), "<p>page</p>");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn failures_are_reported() {
        let dir = scratch("fail");
        let html = dir.join("missing.html");
        let pdf = dir.join("doc.pdf");
        // An old PDF from an earlier run does not count as this run's.
        std::fs::write(&pdf, "old").unwrap();
        let e = make_pdf(copy_command(), &html, &pdf).unwrap_err();
        assert!(e.contains("exited with"), "{e}");
        assert!(!pdf.exists());
        let e = make_pdf("xylem-no-such-pdf-program {input} {output}", &html, &pdf).unwrap_err();
        assert!(e.contains("Could not run"), "{e}");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_program_that_runs_too_long_is_stopped() {
        let dir = scratch("slow");
        let slow = if cfg!(windows) {
            // The placeholders go to `rem`, which ignores them.
            "cmd /c ping -n 30 127.0.0.1 & rem {input} {output}"
        } else {
            "sh -c \"sleep 30\" {input} {output}"
        };
        let started = Instant::now();
        let e = make_pdf_within(
            slow,
            &dir.join("a.html"),
            &dir.join("a.pdf"),
            Duration::from_millis(500),
        )
        .unwrap_err();
        assert!(e.contains("did not finish"), "{e}");
        assert!(started.elapsed() < Duration::from_secs(20));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn long_error_output_is_cut_to_its_end() {
        let text: String = (0..50).map(|i| format!("line {i}\n")).collect();
        let r = readable(&text);
        assert!(r.starts_with("line 42") && r.ends_with("line 49"), "{r}");
        assert!(readable(&"x".repeat(2000)).chars().count() <= ERROR_CHARS + 1);
    }
}

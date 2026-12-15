//! File I/O: native `.pfcg` JSON documents (`.ganttry` and `.gantry` files
//! from before the renames still open) and CSV export.

use crate::model::{fmt_datetime, Project};
use crate::schedule::schedule;
use serde::{Deserialize, Serialize};
use std::path::Path;

pub const EXTENSION: &str = "pfcg";
/// Extensions from before the app was renamed — "Gantry" (0.1–0.2) and
/// "Ganttry" (0.3) — still opened.
pub const LEGACY_EXTENSIONS: [&str; 2] = ["ganttry", "gantry"];
const FORMAT: &str = "projectfcg-project";
const LEGACY_FORMATS: [&str; 2] = ["ganttry-project", "gantry-project"];

/// True if `path` looks like a project file (current or an older name).
pub fn is_project_file(name: &str) -> bool {
    let n = name.to_lowercase();
    std::iter::once(EXTENSION).chain(LEGACY_EXTENSIONS).any(|e| n.ends_with(&format!(".{e}")))
}
const VERSION: u32 = 1;

#[derive(Serialize, Deserialize)]
struct FileEnvelope {
    format: String,
    version: u32,
    project: Project,
}

pub fn to_json(p: &Project) -> Result<String, String> {
    let env = FileEnvelope {
        format: FORMAT.into(),
        version: VERSION,
        project: p.clone(),
    };
    serde_json::to_string_pretty(&env).map_err(|e| e.to_string())
}

/// A repeatable event namespace for formats without a stored ProjectFCG ID.
/// Hash the source once on import. Subsequent native saves persist the ID.
pub(crate) fn imported_calendar_id(bytes: &[u8]) -> u64 {
    bytes.iter().fold(0xcbf29ce484222325u64, |v, &b| {
        (v ^ u64::from(b)).wrapping_mul(0x100000001b3)
    }).max(1)
}

pub fn from_json(text: &str) -> Result<Project, String> {
    let env: FileEnvelope =
        serde_json::from_str(text).map_err(|e| format!("Not a valid ProjectFCG file: {e}"))?;
    if env.format != FORMAT && !LEGACY_FORMATS.contains(&env.format.as_str()) {
        return Err(format!("Unrecognised file format \"{}\"", env.format));
    }
    if env.version > VERSION {
        return Err(format!(
            "This file was saved by a newer version of ProjectFCG (format v{}).",
            env.version
        ));
    }
    let mut p = env.project;
    // Reopening an older file before its next save must give the same IDs.
    if p.calendar_id == 0 {
        p.calendar_id = imported_calendar_id(text.as_bytes());
    }
    // a hand-edited or damaged file: values into range, unique IDs
    p.sanitize();
    p.restore_summary_overheads();
    p.repair_board();
    p.repair_risks();
    p.repair_system();
    p.repair_calendars();
    p.repair_custom_fields();
    p.views.repair();
    schedule(&mut p);
    Ok(p)
}

pub fn save(p: &Project, path: &Path) -> Result<(), String> {
    let json = to_json(p)?;
    #[cfg(not(target_arch = "wasm32"))]
    crate::recovery::backup_previous(path, json.as_bytes()).map_err(|e| format!("Could not back up {}: {e}", path.display()))?;
    // atomically, flushed to disk: a crash or power cut mid-save never
    // truncates the user's file
    crate::recovery::write_atomic(path, json.as_bytes()).map_err(|e| format!("Couldn't save {}: {e}", path.display()))
}

pub fn load(path: &Path) -> Result<Project, String> {
    let text = std::fs::read_to_string(path)
        .map_err(|e| format!("Couldn't open {}: {e}", path.display()))?;
    from_json(&text)
}

/// A CSV cell that a spreadsheet will show as text, never run as a
/// formula. Excel and others treat a cell starting with = + - @ (or a tab
/// or carriage return) as a formula, and a formula can send the sheet's
/// contents to a web address (WEBSERVICE, HYPERLINK, DDE): a task named
/// `=WEBSERVICE("https://…"&A2)`, say from an imported file, would do that
/// when the export is opened. Such a cell gets a leading apostrophe, as
/// OWASP recommends; a plain number ("-5", "+3.5") is left as it is.
pub fn csv_safe(s: &str) -> std::borrow::Cow<'_, str> {
    let risky = s.starts_with(['=', '+', '-', '@', '\t', '\r']) && s.trim().parse::<f64>().is_err();
    if risky {
        std::borrow::Cow::Owned(format!("'{s}"))
    } else {
        std::borrow::Cow::Borrowed(s)
    }
}

/// Undo [`csv_safe`] when reading a CSV back: an apostrophe before a
/// formula character is dropped.
pub fn csv_unsafe(s: &str) -> &str {
    match s.strip_prefix('\'') {
        Some(rest) if rest.starts_with(['=', '+', '-', '@', '\t', '\r']) && rest.trim().parse::<f64>().is_err() => rest,
        _ => s,
    }
}

fn csv_escape(s: &str) -> String {
    let s = csv_safe(s);
    if s.contains([',', '"', '\n', '\r']) {
        format!("\"{}\"", s.replace('"', "\"\""))
    } else {
        s.to_string()
    }
}

/// Export the Entry table (plus slack/critical) as CSV.
pub fn to_csv(p: &Project) -> String {
    let mut out = String::from(
        "ID,Outline,Mode,Name,Duration,Start,Finish,Predecessors,% Complete,Total Slack,Critical\n",
    );
    let ds = &p.settings.durations;
    for (i, t) in p.tasks.iter().enumerate() {
        let dur = if t.calc.is_summary {
            p.format_duration_minutes(t.calc.summary_duration, crate::duration::DurUnit::Day)
        } else {
            t.duration.format(ds)
        };
        let row = [
            (i + 1).to_string(),
            t.calc.outline_number.clone(),
            format!("{:?}", t.mode),
            format!("{}{}", "  ".repeat(t.outline_level as usize - 1), t.name),
            dur,
            t.calc.start.map(fmt_datetime).unwrap_or_default(),
            t.calc.finish.map(fmt_datetime).unwrap_or_default(),
            p.predecessors_text(i),
            format!("{}%", crate::duration::fmt_num(t.calc.percent_complete)),
            p.format_duration_minutes(t.calc.total_slack, crate::duration::DurUnit::Day),
            if t.calc.critical { "Yes" } else { "No" }.to_string(),
        ];
        out.push_str(
            &row.iter()
                .map(|c| csv_escape(c))
                .collect::<Vec<_>>()
                .join(","),
        );
        out.push('\n');
    }
    out
}

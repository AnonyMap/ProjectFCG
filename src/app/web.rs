//! The web build's link to the browser: opening and saving files, the
//! tab title, the "leave with unsaved changes?" warning, browser storage
//! for preferences and AutoRecover.
//!
//! Files:
//! * In Chrome and Edge (the File System Access API), Open and Save As
//!   use the system's file dialogs, and Save writes back to the same file,
//!   as on the desktop. The browser asks once per file for permission to
//!   save changes to it. A write lands in a temporary file that replaces
//!   the original only when it's complete, so a failed save never leaves
//!   half a plan.
//! * Elsewhere, Open uploads a file and Save downloads a copy.
//!
//! The browser's answers come back asynchronously: they're queued here
//! and applied at the start of the next frame (`poll`).

use super::{PendingAction, ProjectFcgApp};
use std::cell::RefCell;
use std::path::PathBuf;
use wasm_bindgen::prelude::*;
use wasm_bindgen_futures::JsFuture;

// The functions are globals defined by web/pfcg.js, which the page loads
// before the app (a plain script: the single-file build runs from file://,
// where browsers don't load JavaScript modules).
#[wasm_bindgen]
extern "C" {
    pub(super) fn pfcg_shortcut_allowed(letter: &str) -> bool;
    fn pfcg_can_save_in_place() -> bool;
    fn pfcg_has_handle() -> bool;
    fn pfcg_can_write_quietly() -> bool;
    fn pfcg_forget_handle();
    fn pfcg_accept_handle(handle: JsValue);
    fn pfcg_pick_destination(name: &str, kind: &str) -> js_sys::Promise;
    fn pfcg_write_destination(dest: JsValue, data: &[u8], kind: &str, mime: &str) -> js_sys::Promise;
    fn pfcg_recovery_key() -> String;
    fn pfcg_recovery_keys() -> js_sys::Promise;
    fn pfcg_set_title(t: &str);
    fn pfcg_set_dirty(d: bool);
    fn pfcg_open(kind: &str) -> js_sys::Promise;
    fn pfcg_save_as(name: &str, data: &[u8], kind: &str, mime: &str) -> js_sys::Promise;
    fn pfcg_save(data: &[u8]) -> js_sys::Promise;
    fn pfcg_open_pdf(data: &[u8], name: &str) -> bool;
    fn pfcg_store_get(k: &str) -> Option<String>;
    fn pfcg_store_set(k: &str, v: &str) -> bool;
    fn pfcg_store_remove(k: &str);
}

pub fn store_get(k: &str) -> Option<String> {
    pfcg_store_get(k)
}
pub fn store_set(k: &str, v: &str) -> bool {
    pfcg_store_set(k, v)
}

/// What a file dialog was for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum OpenKind {
    Project,
    JiraCsv,
    Portfolio(super::filebrowser::Mode),
}

enum Done {
    Opened(OpenKind, String, Vec<u8>, JsValue),
    /// Saved the project (`as_new`: under a name just picked) at the
    /// edit generation `gen`.
    Saved { name: String, gen: u64, as_new: bool, calendar_id: Option<u64> },
    /// Save found no file to write to: ask for one.
    NeedsName,
    Exported(String),
    BackgroundError(String),
    /// A file dropped onto the page, read.
    Dropped(String, Vec<u8>),
    Cancelled,
    Failed(String),
    /// AutoSave wrote the file (at generation `gen`), or couldn't.
    AutoSaved { name: String, gen: u64 },
    AutoFailed(String),
}

thread_local! {
    static DONE: RefCell<Vec<Done>> = const { RefCell::new(Vec::new()) };
}

fn finish(ctx: &egui::Context, d: Done) {
    DONE.with(|q| q.borrow_mut().push(d));
    ctx.request_repaint();
}

fn js_error(e: JsValue) -> String {
    js_sys::Reflect::get(&e, &"message".into()).ok().and_then(|m| m.as_string()).or_else(|| e.as_string()).unwrap_or_else(|| format!("{e:?}"))
}

#[derive(Default)]
pub struct WebState {
    /// An open or save dialog, or a save, is under way.
    pub busy: bool,
    /// What to do once the save under way succeeds (the "save changes?"
    /// prompt's New / Open).
    after_save: Option<PendingAction>,
    title: String,
    dirty_shown: Option<bool>,
    /// AutoRecover: the generation last copied to browser storage, and
    /// when the plan first changed after it.
    recovered_gen: Option<u64>,
    changed_at: Option<web_time::Instant>,
    /// A copy found at startup: (file name, when, JSON).
    offer: Option<(String, String, String)>,
    recovery_keys: Vec<String>,
    // Original record retained until a recovered plan is safely saved.
    source: Option<(String, String)>,
}

impl WebState {
    fn remove_source(&mut self) {
        if let Some((key, original)) = self.source.take() {
            if pfcg_store_get(&key).as_ref() == Some(&original) {
                pfcg_store_remove(&key);
            }
        }
    }

    fn clear_recovery(&mut self) {
        pfcg_store_remove(&pfcg_recovery_key());
        self.remove_source();
        self.recovered_gen = None;
    }

    /// A different plan is open: AutoRecover starts over, and Save writes
    /// to the browser's file only when the plan came from one.
    pub fn reset_for_new_plan(&mut self, from_file: bool) {
        self.clear_recovery();
        self.changed_at = None;
        if !from_file {
            pfcg_forget_handle();
        }
    }
}

const PREFS_KEY: &str = "projectfcg.prefs";

impl ProjectFcgApp {
    pub fn web_ctx(&self) -> Option<egui::Context> {
        self.web_ctx.clone()
    }

    /// File ▸ Open (or Import Jira CSV): the browser's file picker.
    pub fn web_open(&mut self, kind: OpenKind) {
        let Some(ctx) = self.web_ctx() else { return };
        if self.web.busy {
            return;
        }
        self.web.busy = true;
        let p = pfcg_open(if kind == OpenKind::JiraCsv { "csv" } else { "project" });
        wasm_bindgen_futures::spawn_local(async move {
            let d = match JsFuture::from(p).await {
                Ok(v) if v.is_null() || v.is_undefined() => Done::Cancelled,
                Ok(v) => {
                    let name = js_sys::Reflect::get(&v, &"name".into()).ok().and_then(|n| n.as_string()).unwrap_or_default();
                    let bytes = js_sys::Reflect::get(&v, &"bytes".into()).map(|b| js_sys::Uint8Array::new(&b).to_vec()).unwrap_or_default();
                    let handle = js_sys::Reflect::get(&v, &"handle".into()).unwrap_or(JsValue::NULL);
                    Done::Opened(kind, name, bytes, handle)
                }
                Err(e) => Done::Failed(format!("Couldn't open the file: {}", js_error(e))),
            };
            finish(&ctx, d);
        });
    }

    fn project_bytes(&mut self) -> Option<Vec<u8>> {
        match crate::io::to_json(&self.project) {
            Ok(s) => Some(s.into_bytes()),
            Err(e) => {
                self.error(e);
                None
            }
        }
    }

    /// File ▸ Save: back to the open file, or Save As when there's none.
    pub fn web_save(&mut self) {
        let Some(ctx) = self.web_ctx() else { return };
        if self.web.busy {
            return;
        }
        if !pfcg_has_handle() {
            return self.web_save_as(false);
        }
        let Some(bytes) = self.project_bytes() else { return };
        self.web.busy = true;
        self.web.after_save = self.pending.take();
        let gen = self.history.generation();
        let p = pfcg_save(&bytes);
        self.set_status("Saving…");
        wasm_bindgen_futures::spawn_local(async move {
            let d = match JsFuture::from(p).await {
                Ok(v) => match v.as_string() {
                    Some(name) => Done::Saved { name, gen, as_new: false, calendar_id: None },
                    None => Done::NeedsName,
                },
                Err(e) => Done::Failed(format!("Couldn't save: {}", js_error(e))),
            };
            finish(&ctx, d);
        });
    }

    /// AutoSave: write to the open file in the background, with no dialog.
    pub(super) fn web_autosave(&mut self) {
        let Some(ctx) = self.web_ctx() else { return };
        if self.web.busy || !pfcg_can_write_quietly() {
            return;
        }
        let Some(bytes) = self.project_bytes() else { return };
        self.web.busy = true;
        let gen = self.history.generation();
        let p = pfcg_save(&bytes);
        wasm_bindgen_futures::spawn_local(async move {
            let d = match JsFuture::from(p).await {
                Ok(v) => match v.as_string() {
                    Some(name) => Done::AutoSaved { name, gen },
                    None => Done::AutoFailed("the file is no longer open".into()),
                },
                Err(e) => Done::AutoFailed(js_error(e)),
            };
            finish(&ctx, d);
        });
    }

    /// File ▸ Save As: the browser's save dialog (Chrome, Edge), or a
    /// download.
    pub fn web_save_as(&mut self, explicit: bool) {
        let Some(ctx) = self.web_ctx() else { return };
        if self.web.busy {
            return;
        }
        self.web.busy = true;
        self.web.after_save = self.pending.take();
        let gen = self.history.generation();
        let mut snapshot = self.project.clone();
        let name = format!("{}.{}", self.file_stem(), crate::io::EXTENSION);
        let picker = pfcg_pick_destination(&name, "pfcg");
        wasm_bindgen_futures::spawn_local(async move {
            let save = async {
                let dest = JsFuture::from(picker).await.map_err(js_error)?;
                if dest.is_null() {
                    return Ok::<_, String>(Done::Cancelled);
                }
                let name = js_sys::Reflect::get(&dest, &"name".into()).map_err(js_error)?
                    .as_string().ok_or("Missing file name")?;
                let same_file = js_sys::Reflect::get(&dest, &"sameFile".into())
                    .map_err(js_error)?.as_bool().unwrap_or(false);
                let calendar_id = (explicit && !same_file).then(crate::Project::fresh_calendar_id);
                if let Some(id) = calendar_id {
                    snapshot.calendar_id = id;
                }
                Self::apply_file_title(&mut snapshot.title, std::path::Path::new(&name));
                let json = crate::io::to_json(&snapshot)?;
                let write = pfcg_write_destination(dest, json.as_bytes(), "pfcg", "application/octet-stream");
                JsFuture::from(write).await.map_err(js_error)?;
                Ok(Done::Saved { name, gen, as_new: true, calendar_id })
            };
            finish(&ctx, save.await.unwrap_or_else(|e| Done::Failed(format!("Couldn't save: {e}"))));
        });
    }

    fn file_stem(&self) -> String {
        let t = self.project.title.trim();
        let t = if t.is_empty() { "Project1" } else { t };
        t.chars().map(|c| if "/\\:*?\"<>|".contains(c) { '_' } else { c }).collect()
    }

    /// An export (CSV, XML, PDF, picture): Save As in its own format.
    pub fn web_export(&mut self, purpose: super::filebrowser::Mode) {
        use super::filebrowser::Mode;
        let Some(ctx) = self.web_ctx() else { return };
        let stem = self.file_stem();
        let (bytes, name, kind, mime) = match purpose {
            Mode::ExportWorkbook => match crate::exchange::workbook(&self.project) {
                Ok(bytes) => (bytes, format!("{stem}.xlsx"), "xlsx", "application/vnd.openxmlformats-officedocument.spreadsheetml.sheet"),
                Err(e) => return self.error(e),
            },
            Mode::ExportCalendar => match Ok::<_, String>(crate::exchange::calendar(&self.project).into_bytes()) {
                Ok(bytes) => (bytes, format!("{stem}.ics"), "ics", "text/calendar"),
                Err(e) => return self.error(e),
            },
            Mode::ExportTimeline => match crate::exchange::timeline(&self.project).map(String::into_bytes) {
                Ok(bytes) => (bytes, format!("{stem}.svg"), "svg", "image/svg+xml"),
                Err(e) => return self.error(e),
            },
            Mode::ExportCsv => (crate::io::to_csv(&self.project).into_bytes(), format!("{stem}.csv"), "csv", "text/csv"),
            Mode::ExportRisksCsv => (self.project.risks_csv().into_bytes(), format!("{stem} - Risks.csv"), "csv", "text/csv"),
            Mode::ExportJiraCsv => (crate::jira::export_csv(&self.project).into_bytes(), format!("{stem} - Jira.csv"), "csv", "text/csv"),
            Mode::ExportXml => (crate::mspdi::to_xml(&self.project).into_bytes(), format!("{stem}.xml"), "xml", "application/xml"),
            Mode::ExportPdf => (super::print::print_pdf(self, &self.print_options), format!("{stem}.pdf"), "pdf", "application/pdf"),
            Mode::ExportPng => match std::mem::take(&mut self.picture) {
                super::Picture::Ready(b) => (b, format!("{stem} - {}.png", self.view.main.label()), "png", "image/png"),
                _ => return,
            },
            _ => return,
        };
        let p = pfcg_save_as(&name, &bytes, kind, mime);
        wasm_bindgen_futures::spawn_local(async move {
            let d = match JsFuture::from(p).await {
                Ok(v) => match v.as_string() {
                    Some(name) => Done::Exported(name),
                    None => return,
                },
                Err(e) => Done::BackgroundError(format!("Couldn't export: {}", js_error(e))),
            };
            finish(&ctx, d);
        });
    }

    /// Print: the PDF opens in a new tab, where the browser prints it.
    pub fn web_print(&mut self) {
        let pdf = super::print::print_pdf(self, &self.print_options);
        let name = format!("{} - print.pdf", self.file_stem());
        if pfcg_open_pdf(&pdf, &name) {
            self.set_status("The PDF opened in a new tab: print it from there");
        } else {
            self.set_status("The browser blocked the new tab, so the PDF was downloaded instead");
        }
    }

    /// Files dropped onto the page: read the first (browsers read files
    /// asynchronously), then open it as File ▸ Open would.
    pub fn web_read_dropped(&mut self, ctx: &egui::Context) {
        let Some(f) = ctx.input(|i| i.raw.dropped_files.first().cloned()) else { return };
        let ctx = ctx.clone();
        wasm_bindgen_futures::spawn_local(async move {
            let name = f.path().to_string_lossy().to_string();
            let d = match f.bytes_async().await {
                Ok(b) => Done::Dropped(name, b),
                Err(e) => Done::BackgroundError(format!("Couldn't read {name}: {e}")),
            };
            finish(&ctx, d);
        });
    }

    /// A dropped file's contents.
    pub fn web_dropped(&mut self, name: String, bytes: Vec<u8>) {
        self.web_open_bytes(name, bytes, JsValue::NULL);
    }

    fn web_open_bytes(&mut self, name: String, bytes: Vec<u8>, handle: JsValue) {
        if name.to_lowercase().ends_with(".xlsx") { return self.open_workbook(&bytes); }
        if name.to_lowercase().ends_with(".mpp") { return self.open_mpp(&bytes); }
        let text = match String::from_utf8(bytes) {
            Ok(t) => t,
            Err(_) => return self.error(format!("{name} isn't a ProjectFCG or Project XML file.")),
        };
        if name.to_lowercase().ends_with(".xml") {
            return self.open_xml_text(&text, &name);
        }
        match crate::io::from_json(&text) {
            Ok(p) => {
                // the name shows in the title; Save writes back through the
                // browser's handle (when it gave one), never to this path
                pfcg_accept_handle(handle);
                let keep = pfcg_has_handle();
                self.replace_project(p, Some(PathBuf::from(&name)));
                if keep {
                    self.set_status(format!("Opened {name}"));
                } else {
                    self.path = None;
                    self.set_status(format!("Opened {name}. Save will ask where to save it."));
                }
            }
            Err(e) => self.error(e),
        }
    }

    /// Every frame: apply the browser's answers, keep the tab's title and
    /// unsaved-changes warning up to date, and copy unsaved work to browser
    /// storage.
    pub fn web_poll(&mut self, ctx: &egui::Context) {
        if self.web_ctx.is_none() {
            self.web_ctx = Some(ctx.clone());
        }
        let done: Vec<Done> = DONE.with(|q| std::mem::take(&mut *q.borrow_mut()));
        for d in done {
            match d {
                Done::Opened(OpenKind::Project, name, bytes, handle) => {
                    self.web.busy = false;
                    self.web_open_bytes(name, bytes, handle);
                }
                Done::Opened(OpenKind::Portfolio(mode), name, bytes, _) => {
                    self.web.busy = false;
                    self.portfolio_file(mode, &name, &bytes);
                }
                Done::Opened(OpenKind::JiraCsv, name, bytes, _) => {
                    self.web.busy = false;
                    self.start_jira_import_bytes(bytes, &name);
                }
                Done::Saved { name, gen, as_new, calendar_id } => {
                    self.web.busy = false;
                    if let Some(id) = calendar_id {
                        self.project.calendar_id = id;
                    }
                    if as_new && self.history.generation() == gen {
                        Self::apply_file_title(&mut self.project.title, std::path::Path::new(&name));
                    }
                    let can_reopen = pfcg_has_handle();
                    self.path = can_reopen.then(|| PathBuf::from(&name));
                    // edits made while the browser was writing are still unsaved
                    self.dirty = self.history.generation() != gen;
                    if !self.dirty {
                        self.web.clear_recovery();
                    }
                    self.set_status(if can_reopen {
                        format!("Saved {name}")
                    } else {
                        format!("Downloaded {name}. This browser can't save into files (Chrome and Edge can), so each Save downloads a copy.")
                    });
                    if let Some(a) = self.web.after_save.take() {
                        if !self.dirty {
                            self.deferred_action = Some(a);
                        }
                    }
                }
                Done::NeedsName => {
                    self.web.busy = false;
                    let after = self.web.after_save.take();
                    self.pending = after;
                    self.web_save_as(false);
                }
                Done::BackgroundError(e) => self.error(e),
                Done::Exported(name) => self.set_status(format!("Saved {name}")),
                Done::Dropped(name, bytes) => self.guarded(PendingAction::OpenBytes(name, bytes), ctx),
                Done::Cancelled => {
                    self.web.busy = false;
                    self.web.after_save = None;
                }
                Done::AutoSaved { name, gen } => {
                    self.web.busy = false;
                    self.dirty = self.history.generation() != gen;
                    if !self.dirty {
                        self.web.clear_recovery();
                    }
                    self.set_status(format!("AutoSaved {name} at {}", chrono::Local::now().format("%-I:%M %p")));
                }
                Done::AutoFailed(e) => {
                    self.web.busy = false;
                    self.autosave.paused = true;
                    self.set_status(format!("AutoSave paused: couldn't write the file ({e}). Save (Ctrl+S) to try again."));
                }
                Done::Failed(e) => {
                    self.web.busy = false;
                    self.web.after_save = None;
                    self.error(e);
                }
            }
        }
        let title = format!("{}{} - {}", if self.dirty { "*" } else { "" }, self.file_name(), super::APP_NAME);
        if title != self.web.title {
            pfcg_set_title(&title);
            self.web.title = title;
        }
        if self.web.dirty_shown != Some(self.dirty) {
            pfcg_set_dirty(self.dirty);
            self.web.dirty_shown = Some(self.dirty);
        }
        self.web_autorecover();
    }

    /// AutoRecover in the browser: unsaved work is copied to the browser's
    /// storage 10 s after the last change, and offered back next time.
    fn web_autorecover(&mut self) {
        if !self.dirty {
            self.web.changed_at = None;
            return;
        }
        let g = self.history.generation();
        if self.web.recovered_gen == Some(g) {
            return;
        }
        let since = *self.web.changed_at.get_or_insert_with(web_time::Instant::now);
        if since.elapsed() < std::time::Duration::from_secs(10) {
            if let Some(ctx) = &self.web_ctx {
                ctx.request_repaint_after(std::time::Duration::from_secs(10));
            }
            return;
        }
        self.web.changed_at = None;
        let Ok(json) = crate::io::to_json(&self.project) else { return };
        let when = chrono::Local::now().format("%a %-m/%-d %-I:%M %p").to_string();
        let rec = serde_json::json!({ "name": self.file_name(), "when": when, "plan": json }).to_string();
        if pfcg_store_set(&pfcg_recovery_key(), &rec) {
            self.web.recovered_gen = Some(g);
            self.web.remove_source();
        } else {
            self.set_status("AutoRecover: the browser's storage is full, so unsaved work isn't being kept. Save to a file.");
        }
    }

    /// At startup: a copy left by a tab that closed without saving.
    pub fn web_find_recovery(&mut self) {
        while let Some(key) = self.web.recovery_keys.pop() {
            let Some(s) = pfcg_store_get(&key) else { continue };
            let Ok(v) = serde_json::from_str::<serde_json::Value>(&s) else { continue };
            let get = |k: &str| v.get(k).and_then(|v| v.as_str()).unwrap_or_default().to_string();
            self.web.offer = Some((get("name"), get("when"), get("plan")));
            self.web.source = Some((key, s));
            break;
        }
    }

    pub fn web_recovery_dialog(&mut self, ctx: &egui::Context) {
        let Some((name, when, _)) = &self.web.offer else { return };
        let (mut restore, mut discard, mut later) = (false, false, false);
        super::dialogs::modal(ctx, "web_recover", "Recover unsaved work", 420.0, |ui| {
            ui.label(format!("'{name}' has a recovery copy ({when})."));
            ui.label("Recover them? Save them to a file afterwards to keep them.");
            ui.separator();
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                later = ui.button("Later").clicked();
                discard = ui.button("Discard").clicked();
                restore = ui.button(egui::RichText::new("Recover").strong()).clicked();
            });
        });
        if restore {
            let Some((name, _, plan)) = self.web.offer.take() else { return };
            match crate::io::from_json(&plan) {
                Ok(p) => {
                    let source = self.web.source.take();
                    self.replace_project(p, None);
                    self.web.source = source;
                    self.dirty = true;
                    self.set_status(format!("Recovered '{name}': save it to keep it"));
                }
                Err(e) => {
                    self.web.source = None;
                    self.error(format!("The recovered copy couldn't be read: {e}"));
                }
            }
        } else if discard || later {
            self.web.offer = None;
            if discard {
                self.web.remove_source();
            } else {
                self.web.source = None;
            }
            self.web_find_recovery();
        }
    }
}

/// Preferences live in the browser's storage.
pub fn load_prefs() -> Option<super::prefs::Prefs> {
    pfcg_store_get(PREFS_KEY).and_then(|s| serde_json::from_str::<super::prefs::Prefs>(&s).ok()).map(|p| p.sanitized())
}

pub fn save_prefs(p: &super::prefs::Prefs) {
    if let Ok(s) = serde_json::to_string(p) {
        pfcg_store_set(PREFS_KEY, &s);
    }
}

/// Is saving back to the same file possible here (Chrome, Edge)?
pub fn can_save_in_place() -> bool {
    pfcg_can_save_in_place()
}

/// Can the open file be written without asking (it has been saved to, or
/// picked in Save As, since the page opened)? Browsers only ask for
/// permission in answer to a click, so AutoSave waits for the first Save.
pub fn can_write_quietly() -> bool {
    pfcg_can_write_quietly()
}

/// Start the app on the page's canvas.
pub fn start() {
    use wasm_bindgen::JsCast;
    let web_options = eframe::WebOptions::default();
    wasm_bindgen_futures::spawn_local(async {
        let Some(document) = web_sys::window().and_then(|w| w.document()) else { return };
        let Some(canvas) = document.get_element_by_id("projectfcg").and_then(|c| c.dyn_into::<web_sys::HtmlCanvasElement>().ok()) else {
            web_sys::console::error_1(&"ProjectFCG: no <canvas id=\"projectfcg\"> on the page".into());
            return;
        };
        let keys = JsFuture::from(pfcg_recovery_keys()).await.unwrap_or(JsValue::NULL);
        let started = eframe::WebRunner::new()
            .start(
                canvas,
                web_options,
                Box::new(move |cc| {
                    let mut app = if web_sys::window().and_then(|w| w.location().search().ok()).is_some_and(|s| s.contains("sample")) {
                        ProjectFcgApp::new(super::sample::software_release())
                    } else {
                        ProjectFcgApp::default()
                    };
                    app.web_ctx = Some(cc.egui_ctx.clone());
                    if let Some(p) = load_prefs() {
                        let size = p.text_size;
                        app.prefs = p;
                        app.set_text_size(size);
                    }
                    app.prefs_path = Some(PathBuf::from("browser storage"));
                    if js_sys::Array::is_array(&keys) {
                        app.web.recovery_keys = js_sys::Array::from(&keys).iter().filter_map(|v| v.as_string()).collect();
                    }
                    app.web_find_recovery();
                    Ok(Box::new(app))
                }),
            )
            .await;
        if let (Err(e), Some(el)) = (started, document.get_element_by_id("loading")) {
            el.set_inner_html(&format!("<p>ProjectFCG couldn't start: {e:?}</p><p>It needs WebGL 2; try Chrome or Edge.</p>"));
            return;
        }
        if let Some(el) = document.get_element_by_id("loading") {
            el.remove();
        }
    });
}

//! Window-level navigation and reusable workspace preferences.
use super::{
    columns::{ColumnId, EditKind},
    commands::{Command, Filter},
    dialogs,
    filters::GroupBy,
    ColumnState, DisplayRow, MainView, PendingAction, ProjectFcgApp,
};
use crate::Project;
use egui::{Context, Ui};
use serde::{Deserialize, Serialize};
use std::{
    collections::BTreeMap,
    path::{Path, PathBuf},
};

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Layout {
    columns: Vec<(String, f32)>,
    table_width: f32,
    ppd: f32,
    main: MainView,
    timeline: bool,
    summary: bool,
    outline: bool,
    sort: Vec<(String, bool)>,
    keep_outline: bool,
    filter: Filter,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Template {
    sections: [bool; 5],
    heading: String,
}

impl Default for Template {
    fn default() -> Self {
        Self {
            sections: [true, false, true, false, false],
            heading: String::new(),
        }
    }
}

#[derive(Clone, Default, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Saved {
    pub layouts: BTreeMap<String, Layout>,
    pub templates: BTreeMap<String, Template>,
    pub shortcuts: BTreeMap<String, String>,
}
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Panel {
    Layouts,
    Reports,
    History,
    Keys,
}
#[derive(Default)]
pub struct Workspace {
    pub panel: Option<Panel>,
    pub tabs: Vec<ProjectFcgApp>,
    pub index: usize,
    pub(super) skip_quit_prompt: bool,
    pub first_col: Option<usize>,
    pub copied: String,
    name: String,
    template: Template,
    preview: String,
    versions: Vec<(String, PathBuf)>,
    key: String,
    action: String,
    search: String,
}

// A whole-task clipboard contains file-local row and resource IDs. Keep its
// spreadsheet representation recognizable even across separate windows.
pub(super) const TASK_HEADER: &str = "ProjectFCG Task Name\tDuration\tStart\tFinish\tPredecessors";

// A tab still owns its destination after an external rename or deletion.
// Resolve parent aliases even when the last component no longer exists.
fn destination(path: &Path) -> PathBuf {
    if let Ok(real) = path.canonicalize() {
        return real;
    }
    let absolute = std::path::absolute(path).unwrap_or_else(|_| path.to_owned());
    match (absolute.parent(), absolute.file_name()) {
        (Some(parent), Some(name)) => parent
            .canonicalize()
            .map(|p| p.join(name))
            .unwrap_or(absolute),
        _ => absolute,
    }
}

pub(super) fn same_destination(a: &Path, b: &Path) -> bool {
    a == b || destination(a) == destination(b)
}

impl ProjectFcgApp {
    pub(super) fn publish_copy(&mut self, ctx: &Context, text: String) {
        // A ribbon paste must never replay an older copy from the target tab.
        for tab in &mut self.workspace.tabs {
            tab.clipboard.clear();
            tab.clipboard_assignments.clear();
            tab.workspace.copied.clear();
            if self.clipboard.is_empty() {
                tab.workspace.copied.clone_from(&text);
            }
        }
        self.workspace.copied.clone_from(&text);
        ctx.copy_text(text);
    }

    pub(super) fn block_selected(&self) -> bool {
        self.view.main == MainView::Gantt
            && !self.row_selected
            && (self.selected.len() > 1 || self.workspace.first_col.is_some())
    }

    pub(super) fn edit_block(&mut self, ctx: &Context, command: Command) {
        use super::columns;
        let a = self.workspace.first_col.unwrap_or(self.active_col);
        let Some(range) = self
            .columns
            .get(a.min(self.active_col)..=a.max(self.active_col))
        else {
            return;
        };
        let cols: Vec<_> = range.iter().map(|c| c.id).collect();
        let selected: std::collections::HashSet<_> = self.selected_rows().into_iter().collect();
        let rows: Vec<_> = self
            .display_rows()
            .into_iter()
            .filter_map(|row| match row {
                DisplayRow::Task(r) if selected.contains(&r) => Some(r),
                _ => None,
            })
            .collect();
        if rows.is_empty() {
            return;
        }
        let text = rows
            .iter()
            .map(|&r| {
                cols.iter()
                    .map(|&c| clipboard_text(columns::edit_text(&self.project, r, c)))
                    .collect::<Vec<_>>()
                    .join("\t")
            })
            .collect::<Vec<_>>()
            .join("\n");
        if command != Command::Copy {
            let label = if command == Command::Cut {
                "Cut cells"
            } else {
                "Clear cells"
            };
            if self
                .edit_project(label, |p| {
                    for &row in &rows {
                        for &col in &cols {
                            match col {
                                ColumnId::Name => p.tasks[row].name.clear(),
                                ColumnId::FixedCost => p.tasks[row].fixed_cost = 0.,
                                ColumnId::Predecessors => p.set_predecessors_text(row, "")?,
                                ColumnId::Duration
                                | ColumnId::Notes
                                | ColumnId::Custom(_)
                                | ColumnId::PercentComplete
                                | ColumnId::PhysicalPercentComplete
                                | ColumnId::Deadline
                                | ColumnId::TaskCalendar => columns::reset_cell(p, row, col)?,
                                _ => {
                                    return Err(format!(
                                        "{} cannot be cleared in a block. Nothing was changed.",
                                        col.title()
                                    ))
                                }
                            }
                        }
                    }
                    Ok(())
                })
                .is_none()
            {
                return;
            }
        }
        if command != Command::DeleteKey {
            self.clipboard.clear();
            self.clipboard_assignments.clear();
            self.publish_copy(ctx, text);
        }
    }

    pub fn compare_scheduled(&self, saved: &Project) -> String {
        if self.auto_calc {
            return self.project.compare_project(saved);
        }
        let mut current = self.project.clone();
        crate::schedule(&mut current);
        current.compare_project(saved)
    }

    pub fn save_layout(&mut self, name: &str) {
        if name.trim().is_empty() {
            return;
        }
        let l = Layout {
            columns: self.columns.iter().map(|c| (c.id.key(), c.width)).collect(),
            table_width: self.table_width,
            ppd: self.gantt.ppd,
            main: self.view.main,
            timeline: self.view.timeline,
            summary: self.view.summary_rows,
            outline: self.view.outline_number,
            sort: self
                .view
                .sort
                .keys
                .iter()
                .map(|(c, d)| (c.key(), *d))
                .collect(),
            keep_outline: self.view.sort.keep_outline,
            filter: match self.filter {
                Filter::UsingResource(_) | Filter::Custom(_) => Filter::AllTasks,
                f => f,
            },
        };
        self.prefs.workspace.layouts.insert(name.trim().into(), l);
        self.save_prefs();
    }
    pub fn load_layout(&mut self, name: &str, ctx: &Context) {
        let Some(l) = self.prefs.workspace.layouts.get(name).cloned() else {
            return;
        };
        let columns: Vec<_> = l
            .columns
            .iter()
            .filter_map(|(k, w)| {
                Some(ColumnState {
                    id: ColumnId::from_key(k)?,
                    width: w.clamp(22., 1600.),
                })
            })
            .collect();
        if columns.is_empty() {
            return;
        }
        self.columns = columns;
        self.table_width = l.table_width.clamp(100., 5000.);
        self.active_col = self
            .columns
            .iter()
            .position(|c| c.id == ColumnId::Name)
            .unwrap_or(0);
        self.workspace.first_col = None;
        self.table_scroll_x = 0.;
        self.gantt.ppd = l.ppd.clamp(0.1, 2000.);
        self.view.timeline = l.timeline;
        self.view.summary_rows = l.summary;
        self.view.outline_number = l.outline;
        self.view.sort.keys = l
            .sort
            .iter()
            .filter_map(|(k, d)| Some((ColumnId::from_key(k)?, *d)))
            .collect();
        self.view.sort.keep_outline = l.keep_outline;
        self.execute(Command::SetFilter(l.filter), ctx);
        self.execute(Command::ShowView(l.main), ctx);
    }
    fn can_leave(&mut self) -> bool {
        if self.leveling_job.is_some() || !self.commit_edit() || !self.res_commit_edit() {
            return false;
        }
        self.commit_risk_draft();
        self.commit_system_draft();
        true
    }
    pub fn project_tab(&mut self, p: Project, dirty: bool) {
        if cfg!(target_arch = "wasm32") || !self.can_leave() {
            return;
        }
        let mut fresh = Self::new(p);
        fresh.dirty = dirty;
        // A history copy is a separate document, even before its first save.
        if dirty {
            fresh.project.calendar_id = Project::fresh_calendar_id();
        }
        fresh.use_portal = self.use_portal;
        fresh.prefs_path = self.prefs_path.clone();
        fresh.prefs = self.prefs.clone();
        if let (Some(rec), Some(dir)) = (&self.safety.recovery, &self.safety.state_dir) {
            fresh.safety.enable(rec.clone(), dir.clone());
            fresh.safety.offers.clear();
        }
        let mut tabs = std::mem::take(&mut self.workspace.tabs);
        let i = self.workspace.index;
        tabs.insert(i, std::mem::replace(self, fresh));
        self.workspace.index = tabs.len();
        self.workspace.tabs = tabs;
    }
    pub fn switch_tab(&mut self, index: usize) -> bool {
        if index == self.workspace.index || index > self.workspace.tabs.len() || !self.can_leave() {
            return false;
        }
        let mut tabs = std::mem::take(&mut self.workspace.tabs);
        let old = self.workspace.index;
        let mut next = tabs.remove(if index < old { index } else { index - 1 });
        next.prefs = self.prefs.clone();
        next.last_title.clear();
        next.reclaim_focus = true;
        next.themed = false;
        tabs.insert(
            if index < old { old - 1 } else { old },
            std::mem::replace(self, next),
        );
        self.workspace.tabs = tabs;
        self.workspace.index = index;
        true
    }
    pub fn close_current_tab(&mut self) {
        if self.workspace.tabs.is_empty() {
            return;
        }
        let old = self.workspace.index;
        let next = old.min(self.workspace.tabs.len() - 1);
        let mut tabs = std::mem::take(&mut self.workspace.tabs);
        self.session_closing();
        let prefs = self.prefs.clone();
        *self = tabs.remove(next);
        self.prefs = prefs;
        self.workspace.tabs = tabs;
        self.workspace.index = next;
        self.last_title.clear();
        self.reclaim_focus = true;
    }
    pub fn other_tab_owns(&self, path: &Path) -> bool {
        self.workspace.tabs.iter().any(|tab| {
            tab.path
                .as_deref()
                .is_some_and(|other| same_destination(other, path))
        })
    }
    pub fn open_workspace(&mut self, which: Panel) {
        if !self.can_leave() {
            return;
        }
        self.workspace.panel = Some(which);
        self.workspace.name.clear();
        self.workspace.preview.clear();
        if which == Panel::History {
            self.workspace.versions = versions(self);
        }
    }
    pub fn paste_cells(&mut self, text: &str) -> bool {
        if text.lines().next() == Some(TASK_HEADER) {
            self.error("Whole tasks belong to another plan. Copy a block of cells or use Insert Project to bring in its schedule.");
            return false;
        }
        let grid = crate::jira::parse_delimited(text, '\t', false);
        if grid.is_empty() {
            return false;
        }
        let width = grid[0].len();
        if grid.iter().any(|r| r.len() != width)
            || self
                .workspace
                .first_col
                .unwrap_or(self.active_col)
                .min(self.active_col)
                .saturating_add(width)
                > self.columns.len()
        {
            self.error("Paste a rectangle that fits the visible columns.");
            return false;
        }
        let left = self
            .workspace
            .first_col
            .unwrap_or(self.active_col)
            .min(self.active_col);
        let cols: Vec<_> = self.columns[left..left + width]
            .iter()
            .map(|c| c.id)
            .collect();
        if let Some(c) = cols.iter().find(|c| c.edit_kind() == EditKind::ReadOnly) {
            self.error(format!(
                "{} is calculated. Choose editable columns.",
                c.title()
            ));
            return false;
        }
        let mut rows: Vec<_> = self
            .display_rows()
            .into_iter()
            .filter_map(|r| match r {
                DisplayRow::Task(i) => Some(i),
                _ => None,
            })
            .collect();
        if grid.len() == 1 && self.selected.len() > 1 {
            let sel = self.selected_rows();
            rows.retain(|r| sel.contains(r));
        } else {
            let anchor = if self.workspace.first_col.is_some() {
                self.selected_rows()
                    .into_iter()
                    .collect::<std::collections::HashSet<_>>()
            } else {
                Default::default()
            };
            let active = self.active_index();
            let start = rows
                .iter()
                .position(|&i| anchor.contains(&i) || Some(i) == active)
                .unwrap_or(rows.len());
            rows.drain(..start);
        }
        if grid.len() > rows.len()
            && (self.filter != Filter::AllTasks
                || !self.view.sort.is_by_id()
                || self.group != GroupBy::None)
        {
            self.error("Clear filters, grouping and sorting before appending rows.");
            return false;
        }
        let repeated = self.selected.len() > 1 && grid.len() == 1;
        self.edit_project("Paste cells", |p| {
            while rows.len() < grid.len() {
                rows.push(p.append_task(""))
            }

            let count = if repeated { rows.len() } else { grid.len() };
            for (index, r) in rows.into_iter().take(count).enumerate() {
                let values = &grid[if repeated { 0 } else { index }];
                for (&col, value) in cols.iter().zip(values) {
                    super::columns::set_cell(p, r, col, value)
                        .map_err(|e| format!("Row {} · {} — {e}", r + 1, col.title()))?;
                }
            }
            Ok(())
        })
        .is_some()
    }
}

pub fn versions(app: &ProjectFcgApp) -> Vec<(String, PathBuf)> {
    let mut files = vec![];
    if let Some(path) = app.path.as_ref().and_then(|p| p.canonicalize().ok()) {
        let mut dir = path.into_os_string();
        dir.push(".versions");
        if let Ok(entries) = std::fs::read_dir(dir) {
            for e in entries.flatten() {
                if !e.file_type().is_ok_and(|t| t.is_file()) {
                    continue;
                }
                let n = e.file_name().to_string_lossy().into_owned();
                if n.starts_with("revision-") && n.ends_with(".pfcg") {
                    let label = n
                        .get(9..24)
                        .and_then(|d| {
                            chrono::NaiveDateTime::parse_from_str(d, "%Y%m%dT%H%M%S").ok()
                        })
                        .map(|d| d.format("%Y-%m-%d %H:%M:%S UTC").to_string())
                        .unwrap_or(n);
                    files.push((label, e.path()));
                }
            }
            files.sort_by(|a, b| b.1.cmp(&a.1));
        }
    }
    if let Some(rec) = &app.safety.recovery {
        for o in rec.orphans(std::time::SystemTime::now()) {
            if o.session != app.safety.session
                && !app
                    .workspace
                    .tabs
                    .iter()
                    .any(|tab| tab.safety.session == o.session)
            {
                files.push((
                    format!("Recovered · {} · {}", o.meta.title, o.meta.saved_at),
                    o.plan,
                ));
            }
        }
    }
    files
}

pub fn tabs(app: &mut ProjectFcgApp, ui: &mut Ui) {
    if app.workspace.tabs.is_empty() {
        return;
    }
    let mut switch = None;
    let mut close = false;
    let mut add = false;
    let active = app.workspace.index;
    for t in &mut app.workspace.tabs {
        t.prefs.autorecover_minutes = app.prefs.autorecover_minutes;
        t.autorecover_tick(ui.ctx());
    }
    egui::Panel::top("documents")
        .exact_size(29.)
        .show(ui, |ui| {
            egui::ScrollArea::horizontal().show(ui, |ui| {
                ui.horizontal(|ui| {
                    for i in 0..=app.workspace.tabs.len() {
                        let t = if i == active {
                            &*app
                        } else {
                            &app.workspace.tabs[if i < active { i } else { i - 1 }]
                        };
                        let title = format!("{}{}", if t.dirty { "* " } else { "" }, t.file_name());
                        if ui.selectable_label(i == active, title).clicked() {
                            switch = Some(i)
                        }
                        if i == active
                            && ui
                                .small_button("×")
                                .on_hover_text("Close project")
                                .clicked()
                        {
                            close = true
                        }
                    }
                    add = ui.button("+").on_hover_text("New project tab").clicked();
                })
            });
        });
    if let Some(i) = switch {
        app.switch_tab(i);
    }
    if add {
        app.project_tab(Project::new(chrono::Local::now().date_naive()), false)
    }
    if close && app.can_leave() {
        app.guarded(PendingAction::CloseTab, ui.ctx())
    }
}

fn shortcut_allowed(_letter: &str) -> bool {
    #[cfg(target_arch = "wasm32")]
    return super::web::pfcg_shortcut_allowed(_letter);
    #[cfg(not(target_arch = "wasm32"))]
    return true;
}

impl ProjectFcgApp {
    pub fn custom_key(&mut self, ctx: &Context) -> bool {
        if self.prefs.workspace.shortcuts.is_empty()
            || self.edit.is_some()
            || self.sheet.edit.is_some()
            || ctx.egui_wants_keyboard_input()
        {
            return false;
        }
        let binding = ctx.input(|i| {
            i.events.iter().enumerate().find_map(|(n, e)| {
                let egui::Event::Key {
                    key,
                    pressed: true,
                    modifiers: m,
                    repeat: false,
                    ..
                } = e
                else {
                    return None;
                };
                if !m.shift || !(m.ctrl || m.command) || m.alt || !shortcut_allowed(key.name()) {
                    return None;
                }
                self.prefs
                    .workspace
                    .shortcuts
                    .get(key.name())
                    .map(|id| (n, id.clone()))
            })
        });
        if let Some((n, id)) = binding {
            ctx.input_mut(|i| {
                i.events.remove(n);
            });
            self.run_named_action(&id, ctx);
            return true;
        }
        false
    }
}
const SECTIONS: [(&str, fn(&Project) -> String); 5] = [
    ("Executive", crate::reports::executive),
    ("Portfolio", crate::reports::portfolio),
    ("Cash flow", crate::reports::cash_flow),
    ("Capacity", crate::reports::capacity),
    ("Schedule health", |p| {
        let findings = crate::reports::quality(p);
        let mut out = format!("Schedule health — {} findings\n", findings.len());
        for (i, msg) in findings {
            out += &format!("{} {} — {}\n", i + 1, p.tasks[i].name, msg);
        }
        out
    }),
];

pub fn show(app: &mut ProjectFcgApp, ctx: &Context) {
    let Some(panel) = app.workspace.panel else {
        return;
    };
    let title = match panel {
        Panel::Layouts => "Workspace layouts",
        Panel::Keys => "Custom shortcuts",
        Panel::History => "Version history and recovery",
        Panel::Reports => "Report templates",
    };
    let mut close = false;
    let mut restored = None;
    let keys = dialogs::modal(
        ctx,
        "workspace_tools",
        title,
        (ctx.content_rect().width() - 48.).clamp(290., 710.),
        |ui| {
            if ui.button("Close").clicked() {
                close = true
            }
            egui::ScrollArea::vertical()
                .max_height((ctx.content_rect().height() - 150.).max(140.))
                .show(ui, |ui| {
                    match panel {
                        Panel::History => history_ui(app, ui, &mut restored),
                        Panel::Keys => keys_ui(app, ui),
                        Panel::Reports | Panel::Layouts => {
                            saved_ui(app, ui, ctx, panel, &mut close)
                        }
                    }
                    if !app.workspace.preview.is_empty() {
                        ui.separator();
                        if ui.button("Copy report").clicked() {
                            ctx.copy_text(app.workspace.preview.clone())
                        }
                        ui.add(
                            egui::Label::new(
                                egui::RichText::new(&app.workspace.preview).monospace(),
                            )
                            .selectable(true),
                        );
                    }
                });
        },
    );
    if close || keys.esc || restored.is_some() {
        app.workspace.panel = None;
    }
    if let Some(p) = restored {
        app.project_tab(p, true)
    }
}

fn history_ui(app: &mut ProjectFcgApp, ui: &mut Ui, restored: &mut Option<Project>) {
    ui.label("Compare a copy or open it as an unsaved project in a new tab.");
    if app.workspace.versions.is_empty() {
        ui.weak("No previous saves or available recovery copies.");
    }
    let mut preview = None;
    for (label, path) in &app.workspace.versions {
        ui.horizontal(|ui| {
            let compare = ui.button("Compare").clicked();
            let open = ui.button("Open copy").clicked();
            ui.label(label);
            if compare || open {
                match crate::io::load(path) {
                    Ok(p) if open => *restored = Some(p),
                    Ok(p) => preview = Some(app.compare_scheduled(&p)),
                    Err(e) => preview = Some(e),
                }
            }
        });
    }
    if let Some(text) = preview {
        app.workspace.preview = text;
    }
}
fn keys_ui(app: &mut ProjectFcgApp, ui: &mut Ui) {
    let catalog = super::tell_me::cached_actions();
    let w = &mut app.workspace;
    ui.label("Assign a spare Ctrl+Shift letter (Command+Shift on Mac). Built-in shortcuts stay available.");
    ui.horizontal(|ui| {
        ui.label("Find command");
        ui.text_edit_singleline(&mut w.search);
    });
    let q = w.search.to_lowercase();
    egui::ScrollArea::vertical()
        .id_salt("action_list")
        .max_height(150.)
        .show(ui, |ui| {
            for a in catalog
                .iter()
                .filter(|a| a.label.to_lowercase().contains(&q))
            {
                if ui
                    .selectable_label(w.action == a.id, a.label)
                    .on_hover_text(a.path)
                    .clicked()
                {
                    w.action = a.id.into();
                }
            }
        });
    let saved = &mut app.prefs.workspace.shortcuts;
    let mut changed = false;
    ui.horizontal_wrapped(|ui| {
        egui::ComboBox::from_id_salt("shortcut_letter")
            .selected_text(if w.key.is_empty() { "Letter" } else { &w.key })
            .show_ui(ui, |ui| {
                for letter in 'A'..='Z' {
                    let name = letter.to_string();
                    if let Some(k) = egui::Key::from_name(&name) {
                        if super::commands::shortcut(
                            k,
                            egui::Modifiers::COMMAND | egui::Modifiers::SHIFT,
                        )
                        .is_none()
                            && shortcut_allowed(&name)
                            && !saved.contains_key(&name)
                        {
                            ui.selectable_value(&mut w.key, name.clone(), name);
                        }
                    }
                }
            });
        if let Some(a) = catalog.iter().find(|a| a.id == w.action) {
            if ui
                .add_enabled(
                    !w.key.is_empty() && shortcut_allowed(&w.key),
                    egui::Button::new(format!("Assign to {}", a.label)),
                )
                .clicked()
            {
                saved.insert(std::mem::take(&mut w.key), w.action.clone());
                changed = true;
            }
        }
    });
    for (k, id) in saved.clone() {
        ui.horizontal(|ui| {
            if ui.button("Remove").clicked() {
                saved.remove(&k);
                changed = true;
            }
            ui.label(format!(
                "Ctrl+Shift+{k}   {}{}",
                catalog
                    .iter()
                    .find(|a| a.id == id)
                    .map_or(id.as_str(), |a| a.label),
                if shortcut_allowed(&k) {
                    ""
                } else {
                    " (unavailable in browser)"
                }
            ));
        });
    }
    if changed {
        app.save_prefs()
    }
}
fn saved_ui(app: &mut ProjectFcgApp, ui: &mut Ui, ctx: &Context, panel: Panel, close: &mut bool) {
    let layout = panel == Panel::Layouts;
    if layout {
        ui.label(
            "Save the current view, columns, widths, sort order, built-in filter and Gantt zoom.",
        );
    } else {
        ui.horizontal(|ui| {
            ui.label("Heading");
            ui.text_edit_singleline(&mut app.workspace.template.heading);
        });
        ui.horizontal_wrapped(|ui| {
            for (flag, (label, _)) in app.workspace.template.sections.iter_mut().zip(SECTIONS) {
                ui.checkbox(flag, label);
            }
        });
        if ui.button("Generate report").clicked() {
            let mut calculated;
            let p = if app.auto_calc {
                &app.project
            } else {
                calculated = app.project.clone();
                crate::schedule(&mut calculated);
                &calculated
            };
            app.workspace.preview = app.workspace.template.render(p);
        }
    }
    let names: Vec<_> = if layout {
        app.prefs.workspace.layouts.keys().cloned().collect()
    } else {
        app.prefs.workspace.templates.keys().cloned().collect()
    };
    ui.horizontal(|ui| {
        ui.label("Name");
        ui.text_edit_singleline(&mut app.workspace.name);
        let name = app.workspace.name.trim().to_string();
        if ui
            .add_enabled(
                !name.is_empty() && (layout || app.workspace.template.sections.contains(&true)),
                egui::Button::new(if names.contains(&name) {
                    "Update"
                } else {
                    "Save"
                }),
            )
            .clicked()
        {
            if layout {
                app.save_layout(&name)
            } else {
                app.prefs
                    .workspace
                    .templates
                    .insert(name, app.workspace.template.clone());
                app.save_prefs()
            }
        }
    });
    for name in names {
        ui.horizontal(|ui| {
            if ui.button(if layout { "Apply" } else { "Load" }).clicked() {
                app.workspace.name = name.clone();
                if layout {
                    app.load_layout(&name, ctx);
                    *close = true
                } else {
                    app.workspace.template = app.prefs.workspace.templates[&name].clone();
                    app.workspace.preview.clear();
                }
            }
            if ui.button("Delete").clicked() {
                if layout {
                    app.prefs.workspace.layouts.remove(&name);
                } else {
                    app.prefs.workspace.templates.remove(&name);
                }
                app.save_prefs()
            }
            ui.label(name);
        });
    }
}
impl Template {
    pub fn render(&self, p: &Project) -> String {
        std::iter::once(self.heading.clone())
            .chain(
                SECTIONS
                    .iter()
                    .enumerate()
                    .filter(|(i, _)| self.sections[*i])
                    .map(|(_, (_, f))| f(p)),
            )
            .collect::<Vec<_>>()
            .join("\n\n")
            .trim()
            .to_string()
    }
}

pub(super) fn clipboard_text(text: String) -> String {
    if text.contains(['\n', '\t', '\r', '"']) {
        format!("\"{}\"", text.replace('"', "\"\""))
    } else {
        text
    }
}

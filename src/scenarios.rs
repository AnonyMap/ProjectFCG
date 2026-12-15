//! Named what-if plans and a lightweight change-control register.
//!
//! Scenario payloads are native ProjectFCG JSON with their own planning
//! metadata cleared. Keeping that payload as text prevents snapshots from
//! recursively containing other snapshots.

use crate::model::Project;
use chrono::NaiveDate;
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum ChangeStatus {
    #[default]
    Proposed,
    Approved,
    Rejected,
}

impl ChangeStatus {
    pub const ALL: [Self; 3] = [Self::Proposed, Self::Approved, Self::Rejected];
    pub fn label(self) -> &'static str {
        match self {
            Self::Proposed => "Proposed",
            Self::Approved => "Approved",
            Self::Rejected => "Rejected",
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct ChangeRequest {
    pub id: u32,
    pub title: String,
    pub owner: String,
    pub requested_on: Option<NaiveDate>,
    pub status: ChangeStatus,
    pub budget_impact: f64,
    pub schedule_impact_days: i32,
    pub scope: String,
    pub task_uid: Option<u32>,
    pub rationale: String,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Scenario {
    pub id: u32,
    pub name: String,
    pub description: String,
    /// A ProjectFCG JSON document whose embedded `planning` is always empty.
    pub snapshot: String,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Planning {
    #[serde(default)]
    pub scenarios: Vec<Scenario>,
    #[serde(default)]
    pub changes: Vec<ChangeRequest>,
    #[serde(default = "one")]
    pub next_scenario_id: u32,
    #[serde(default = "one")]
    pub next_change_id: u32,
}

fn one() -> u32 {
    1
}

impl Planning {
    pub fn is_empty(&self) -> bool {
        self.scenarios.is_empty() && self.changes.is_empty()
    }

    fn alloc_scenario_id(&mut self) -> u32 {
        let mut id = self.next_scenario_id.max(1);
        while self.scenarios.iter().any(|s| s.id == id) {
            id = id.wrapping_add(1).max(1);
        }
        self.next_scenario_id = id.wrapping_add(1).max(1);
        id
    }

    fn alloc_change_id(&mut self) -> u32 {
        let mut id = self.next_change_id.max(1);
        while self.changes.iter().any(|c| c.id == id) {
            id = id.wrapping_add(1).max(1);
        }
        self.next_change_id = id.wrapping_add(1).max(1);
        id
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum Section {
    #[default]
    Scenarios,
    Changes,
}

#[derive(Default)]
pub struct Panel {
    initialized: bool,
    section: Section,
    selected_scenario: Option<u32>,
    selected_change: Option<u32>,
    scenario_draft: Option<ScenarioDraft>,
    change_draft: Option<ChangeDraft>,
    compare_text: Option<String>,
    confirm_restore: Option<u32>,
    error: Option<String>,
}

#[derive(Clone, Default)]
struct ScenarioDraft {
    id: Option<u32>,
    name: String,
    description: String,
}

#[derive(Clone, Default)]
struct ChangeDraft {
    id: Option<u32>,
    title: String,
    owner: String,
    requested_on: String,
    status: ChangeStatus,
    budget: String,
    schedule_days: String,
    scope: String,
    task_uid: Option<u32>,
    rationale: String,
}

fn snapshot(p: &Project) -> Result<String, String> {
    let mut clean = p.clone();
    clean.planning = crate::scenarios::Planning::default();
    crate::io::to_json(&clean)
}

fn modal_id() -> egui::Id {
    egui::Id::unique("planning_scenarios_modal")
}

/// Save a named snapshot through the normal undo history.
pub fn capture(app: &mut crate::app::ProjectFcgApp, name: &str, description: &str) -> Option<u32> {
    if app.leveling_job.is_some() {
        app.error("Leveling is running. Wait for it or cancel it first.");
        return None;
    }
    let name = name.trim().to_owned();
    if name.is_empty() {
        app.error("Give the scenario a name.");
        return None;
    }
    let payload = match snapshot(&app.project) {
        Ok(s) => s,
        Err(e) => {
            app.error(format!("Couldn't save scenario: {e}"));
            return None;
        }
    };
    app.edit_project("Save Scenario", move |p| {
        let id = p.planning.alloc_scenario_id();
        p.planning.scenarios.push(Scenario {
            id,
            name,
            description: description.trim().to_owned(),
            snapshot: payload,
        });
        Ok(id)
    })
}

/// Restore a selected snapshot as one undoable edit. Current scenario and
/// change-register data are retained, and edit_project refuses during jobs.
pub fn restore_scenario(app: &mut crate::app::ProjectFcgApp, id: u32) -> Option<()> {
    if app.leveling_job.is_some() {
        app.error("Leveling is running. Wait for it or cancel it first.");
        return None;
    }
    let payload = app
        .project
        .planning
        .scenarios
        .iter()
        .find(|s| s.id == id)?
        .snapshot
        .clone();
    let mut restored = match crate::io::from_json(&payload) {
        Ok(p) => p,
        Err(e) => {
            app.error(format!("This scenario cannot be restored: {e}"));
            return None;
        }
    };
    let planning = app.project.planning.clone();
    restored.calendar_id = app.project.calendar_id;
    restored.planning = planning;
    app.edit_project("Restore Scenario", move |p| {
        *p = restored;
        Ok(())
    })
}

fn open_scenario_edit(panel: &mut Panel, scenario: Option<&Scenario>) {
    panel.scenario_draft = Some(match scenario {
        Some(s) => ScenarioDraft {
            id: Some(s.id),
            name: s.name.clone(),
            description: s.description.clone(),
        },
        None => ScenarioDraft {
            name: "New scenario".into(),
            ..Default::default()
        },
    });
}

fn open_change_edit(panel: &mut Panel, change: Option<&ChangeRequest>) {
    panel.change_draft = Some(match change {
        Some(c) => ChangeDraft {
            id: Some(c.id),
            title: c.title.clone(),
            owner: c.owner.clone(),
            requested_on: c.requested_on.map(|d| d.to_string()).unwrap_or_default(),
            status: c.status,
            budget: c.budget_impact.to_string(),
            schedule_days: c.schedule_impact_days.to_string(),
            scope: c.scope.clone(),
            task_uid: c.task_uid,
            rationale: c.rationale.clone(),
        },
        None => ChangeDraft {
            title: "New change request".into(),
            requested_on: chrono::Local::now().date_naive().to_string(),
            budget: "0".into(),
            schedule_days: "0".into(),
            ..Default::default()
        },
    });
}

/// Show the planning workspace. `changes` opens the change register by default.
pub fn show(app: &mut crate::app::ProjectFcgApp, ctx: &egui::Context, changes: bool) {
    if !app.scenarios.initialized {
        app.scenarios.section = if changes {
            Section::Changes
        } else {
            Section::Scenarios
        };
        app.scenarios.initialized = true;
    }

    let mut close = false;
    let mut capture_now = false;
    let mut restore_now = None;
    let mut delete_scenario = None;
    let mut delete_change = None;
    let mut save_scenario: Option<ScenarioDraft> = None;
    let mut save_change: Option<ChangeDraft> = None;
    let mut edit_scenario = None;
    let mut edit_change = None;
    let mut compare_now = None;
    let mut cancel_scenario_draft = false;
    let mut cancel_change_draft = false;

    egui::Modal::new(modal_id()).show(ctx, |ui| {
        egui::ScrollArea::vertical()
            .max_height((ctx.content_rect().height() - 64.0).max(120.0))
            .show(ui, |ui| {
                ui.set_width((ctx.content_rect().width() - 48.0).clamp(280.0, 760.0));
                ui.horizontal(|ui| {
                    ui.heading("Scenarios & change control");
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if ui.button("Close").clicked() { close = true; }
                    });
                });
                ui.label(egui::RichText::new("Save a decision point, explore an alternative, and keep proposed changes reviewable.").weak());
                ui.add_space(8.0);
                ui.horizontal(|ui| {
                    ui.selectable_value(&mut app.scenarios.section, Section::Scenarios, "Scenarios");
                    ui.selectable_value(&mut app.scenarios.section, Section::Changes, "Change register");
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if app.scenarios.section == Section::Scenarios && ui.button("+ Save current as scenario").clicked() { capture_now = true; }
                        if app.scenarios.section == Section::Changes && ui.button("+ New change").clicked() { edit_change = Some(None); }
                    });
                });
                ui.separator();

                if let Some(err) = &app.scenarios.error { ui.colored_label(egui::Color32::from_rgb(190, 55, 45), err); }
                if app.scenarios.section == Section::Scenarios {
                    let scenarios = &app.project.planning.scenarios;
                    if scenarios.is_empty() {
                        ui.add_space(14.0);
                        ui.label("No scenarios saved yet.");
                        ui.weak("A scenario stores a clean copy of the plan. Restoring it keeps this register and every saved scenario.");
                    }
                    egui::ScrollArea::vertical().max_height(220.0).show(ui, |ui| {
                        for s in scenarios {
                            ui.horizontal(|ui| {
                                let selected = app.scenarios.selected_scenario == Some(s.id);
                                if ui.selectable_label(selected, egui::RichText::new(&s.name).strong()).clicked() { app.scenarios.selected_scenario = Some(s.id); app.scenarios.compare_text = None; app.scenarios.confirm_restore = None; }
                                ui.label(egui::RichText::new(&s.description).weak());
                                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                    if ui.small_button("Delete").clicked() { delete_scenario = Some(s.id); }
                                    if ui.small_button("Edit").clicked() { edit_scenario = Some(s.id); }
                                });
                            });
                        }
                    });
                    if let Some(id) = app.scenarios.selected_scenario {
                        if let Some(s) = app.project.planning.scenarios.iter().find(|s| s.id == id) {
                            ui.separator();
                            ui.horizontal(|ui| {
                                ui.label(egui::RichText::new(&s.name).size(16.0).strong());
                                if ui.button("Compare with current plan").clicked() { compare_now = Some(id); }
                                if ui.button("Restore…").clicked() { app.scenarios.confirm_restore = Some(id); }
                            });
                            ui.label(&s.description);
                            if app.leveling_job.is_some() { ui.weak("Restore is unavailable while resource leveling is running."); }
                            if let Some(report) = &app.scenarios.compare_text {
                                egui::ScrollArea::vertical().max_height(250.0).show(ui, |ui| { ui.monospace(report); });
                            }
                        }
                    }
                    if let Some(id) = app.scenarios.confirm_restore {
                        if let Some(s) = app.project.planning.scenarios.iter().find(|s| s.id == id) {
                            ui.separator();
                            ui.horizontal(|ui| {
                                ui.label(format!("Restore “{}”? The current plan will become an undo step.", s.name));
                                if ui.button("Restore scenario").clicked() { restore_now = Some(id); app.scenarios.confirm_restore = None; }
                                if ui.button("Cancel").clicked() { app.scenarios.confirm_restore = None; }
                            });
                        } else { app.scenarios.confirm_restore = None; }
                    }
                } else {
                    let changes = &app.project.planning.changes;
                    if changes.is_empty() { ui.label("No change requests recorded."); }
                    egui::ScrollArea::both().max_height(210.0).show(ui, |ui| {
                        egui::Grid::new("change_register_grid").striped(true).min_col_width(60.0).show(ui, |ui| {
                            ui.strong("ID"); ui.strong("Request"); ui.strong("Owner"); ui.strong("Status"); ui.strong("Date"); ui.end_row();
                            for c in changes {
                                if ui.selectable_label(app.scenarios.selected_change == Some(c.id), format!("CR-{:03}", c.id)).clicked() { app.scenarios.selected_change = Some(c.id); }
                                ui.label(&c.title); ui.label(if c.owner.is_empty() { "—" } else { &c.owner }); ui.label(c.status.label());
                                ui.label(c.requested_on.map(|d| d.to_string()).unwrap_or_else(|| "—".into()));
                                if ui.small_button("Edit").clicked() { edit_change = Some(Some(c.id)); }
                                if ui.small_button("Delete").clicked() { delete_change = Some(c.id); }
                                ui.end_row();
                            }
                        });
                    });
                    if let Some(id) = app.scenarios.selected_change {
                        if let Some(c) = changes.iter().find(|c| c.id == id) {
                            ui.separator();
                            ui.horizontal(|ui| {
                                ui.label(egui::RichText::new(&c.title).strong());
                                ui.label(egui::RichText::new(c.status.label()).weak());
                                ui.label(format!("Budget {}{:+.2} · Schedule {:+} days", app.project.settings.currency_symbol, c.budget_impact, c.schedule_impact_days));
                            });
                            if !c.scope.is_empty() { ui.label(format!("Scope: {}", c.scope)); }
                            if let Some(uid) = c.task_uid {
                                let task = app.project.tasks.iter().find(|t| t.uid == uid).map(|t| t.name.as_str()).unwrap_or("Task no longer exists");
                                ui.label(format!("Task: {task} (#{uid})"));
                            }
                            if !c.rationale.is_empty() { ui.label(&c.rationale); }
                        }
                    }
                }

                if let Some(draft) = app.scenarios.scenario_draft.as_mut().filter(|_|app.scenarios.section==Section::Scenarios) {
                    ui.separator(); ui.heading(if draft.id.is_some() { "Edit scenario" } else { "Save scenario" });
                    ui.horizontal(|ui| { ui.label("Name"); ui.text_edit_singleline(&mut draft.name); });
                    ui.label("Purpose / assumptions"); ui.text_edit_multiline(&mut draft.description);
                    ui.horizontal(|ui| {
                        if ui.button("Save").clicked() { save_scenario = Some(draft.clone()); }
                        if ui.button("Cancel").clicked() { cancel_scenario_draft = true; }
                    });
                }
                if let Some(draft) = app.scenarios.change_draft.as_mut().filter(|_|app.scenarios.section==Section::Changes) {
                    ui.separator(); ui.heading(if draft.id.is_some() { "Edit change request" } else { "New change request" });
                    egui::Grid::new("change_draft_grid").num_columns(2).show(ui, |ui| {
                        ui.label("Title"); ui.text_edit_singleline(&mut draft.title); ui.end_row();
                        ui.label("Owner"); ui.text_edit_singleline(&mut draft.owner); ui.end_row();
                        ui.label("Requested (YYYY-MM-DD)"); ui.text_edit_singleline(&mut draft.requested_on); ui.end_row();
                        ui.label("Status"); egui::ComboBox::from_id_salt("change_status").selected_text(draft.status.label()).show_ui(ui, |ui| { for s in ChangeStatus::ALL { ui.selectable_value(&mut draft.status, s, s.label()); } }); ui.end_row();
                        ui.label("Budget impact"); ui.text_edit_singleline(&mut draft.budget); ui.end_row();
                        ui.label("Schedule impact (days)"); ui.text_edit_singleline(&mut draft.schedule_days); ui.end_row();
                        ui.label("Affected task");
                        egui::ComboBox::from_id_salt("change_task").selected_text(draft.task_uid.and_then(|id| app.project.tasks.iter().find(|t| t.uid == id).map(|t| format!("{} (#{id})", t.name))).unwrap_or_else(|| "Whole project".into())).show_ui(ui, |ui| {
                            ui.selectable_value(&mut draft.task_uid, None, "Whole project");
                            for t in &app.project.tasks { ui.selectable_value(&mut draft.task_uid, Some(t.uid), format!("{} (#{})", t.name, t.uid)); }
                        }); ui.end_row();
                        ui.label("Scope / impact"); ui.text_edit_multiline(&mut draft.scope); ui.end_row();
                        ui.label("Rationale / notes"); ui.text_edit_multiline(&mut draft.rationale); ui.end_row();
                    });
                    ui.horizontal(|ui| {
                        if ui.button("Save request").clicked() { save_change = Some(draft.clone()); }
                        if ui.button("Cancel").clicked() { cancel_change_draft = true; }
                    });
                }
            });
    });

    if close || ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
        app.analysis.tab = None;
    }
    if cancel_scenario_draft {
        app.scenarios.scenario_draft = None;
    }
    if cancel_change_draft {
        app.scenarios.change_draft = None;
    }
    if capture_now {
        open_scenario_edit(&mut app.scenarios, None);
    }
    if let Some(id) = edit_scenario {
        let s = app
            .project
            .planning
            .scenarios
            .iter()
            .find(|s| s.id == id)
            .cloned();
        open_scenario_edit(&mut app.scenarios, s.as_ref());
    }
    if let Some(id) = edit_change {
        let c = id.and_then(|id| {
            app.project
                .planning
                .changes
                .iter()
                .find(|c| c.id == id)
                .cloned()
        });
        open_change_edit(&mut app.scenarios, c.as_ref());
    }
    if let Some(draft) = save_scenario {
        if draft.name.trim().is_empty() {
            app.scenarios.error = Some("Scenario name is required.".into());
        } else {
            let saved = if let Some(id) = draft.id {
                app.edit_project("Rename Scenario", move |p| {
                    let s = p
                        .planning
                        .scenarios
                        .iter_mut()
                        .find(|s| s.id == id)
                        .ok_or("Scenario was deleted")?;
                    s.name = draft.name.trim().into();
                    s.description = draft.description.trim().into();
                    Ok(id)
                })
            } else {
                capture(app, &draft.name, &draft.description)
            };
            if let Some(id) = saved {
                app.scenarios.selected_scenario = Some(id);
                app.scenarios.scenario_draft = None;
                app.scenarios.error = None;
                app.scenarios.compare_text = None;
            }
        }
    }
    if let Some(draft) = save_change {
        match make_change(draft) {
            Ok(change) => {
                let id = change.id;
                let result = app.edit_project("Update Change Register", move |p| {
                    if id == 0 {
                        let mut c = change;
                        c.id = p.planning.alloc_change_id();
                        let id = c.id;
                        p.planning.changes.push(c);
                        Ok(id)
                    } else {
                        let c = p
                            .planning
                            .changes
                            .iter_mut()
                            .find(|c| c.id == id)
                            .ok_or("Change request was deleted")?;
                        *c = change;
                        Ok(id)
                    }
                });
                if let Some(id) = result {
                    app.scenarios.selected_change = Some(id);
                    app.scenarios.change_draft = None;
                    app.scenarios.error = None;
                }
            }
            Err(e) => app.scenarios.error = Some(e),
        }
    }
    if let Some(id) = delete_scenario {
        app.edit_project("Delete Scenario", move |p| {
            p.planning.scenarios.retain(|s| s.id != id);
            Ok(())
        });
        if app.scenarios.selected_scenario == Some(id) {
            app.scenarios.selected_scenario = None;
            app.scenarios.compare_text = None;
        }
    }
    if let Some(id) = delete_change {
        app.edit_project("Delete Change Request", move |p| {
            p.planning.changes.retain(|c| c.id != id);
            Ok(())
        });
        if app.scenarios.selected_change == Some(id) {
            app.scenarios.selected_change = None;
        }
    }
    if let Some(id) = restore_now {
        if restore_scenario(app, id).is_some() {
            app.analysis.tab = None;
        }
        app.scenarios.compare_text = None;
    }
    if let Some(id) = compare_now {
        let result = app
            .project
            .planning
            .scenarios
            .iter()
            .find(|s| s.id == id)
            .and_then(|s| crate::io::from_json(&s.snapshot).ok())
            .map(|saved| app.compare_scheduled(&saved))
            .unwrap_or_else(|| "The scenario snapshot could not be read.".into());
        app.scenarios.compare_text = Some(result);
    }
}

fn make_change(d: ChangeDraft) -> Result<ChangeRequest, String> {
    let id = d.id.unwrap_or(0);
    let requested_on = if d.requested_on.trim().is_empty() {
        None
    } else {
        Some(
            NaiveDate::parse_from_str(d.requested_on.trim(), "%Y-%m-%d")
                .map_err(|_| "Use YYYY-MM-DD for the requested date.")?,
        )
    };
    let budget_impact = d
        .budget
        .trim()
        .parse::<f64>()
        .map_err(|_| "Budget impact must be a number.")?;
    if !budget_impact.is_finite() {
        return Err("Budget impact must be a finite number.".into());
    }
    let schedule_impact_days = d
        .schedule_days
        .trim()
        .parse::<i32>()
        .map_err(|_| "Schedule impact must be a whole number of days.")?;
    if d.title.trim().is_empty() {
        return Err("Change request title is required.".into());
    }
    Ok(ChangeRequest {
        id,
        title: d.title.trim().into(),
        owner: d.owner.trim().into(),
        requested_on,
        status: d.status,
        budget_impact,
        schedule_impact_days,
        scope: d.scope.trim().into(),
        task_uid: d.task_uid,
        rationale: d.rationale.trim().into(),
    })
}

/// Add a realistic alternative and an initial proposed change to the release sample.
pub fn seed(p: &mut Project) {
    let has_scenario = p
        .planning
        .scenarios
        .iter()
        .any(|s| s.name == "Quality-first release");
    let has_change = p
        .planning
        .changes
        .iter()
        .any(|c| c.title == "Add a second performance test environment");
    if !has_scenario {
        let mut alternative = p.clone();
        alternative.planning = Planning::default();
        if let Some(row) = alternative
            .tasks
            .iter()
            .position(|t| t.name == "Performance testing")
        {
            let mut duration = alternative.tasks[row].duration;
            duration.minutes = duration.minutes.saturating_mul(2);
            let _ = alternative.set_duration(row, duration);
        }
        crate::schedule::schedule(&mut alternative);
        if let Ok(snapshot) = crate::io::to_json(&alternative) {
            let id = p.planning.alloc_scenario_id();
            p.planning.scenarios.push(Scenario { id, name: "Quality-first release".into(), description: "What if performance testing gets twice the planned time? Compare the release date and cost before committing.".into(), snapshot });
        }
    }
    if !has_change {
        let id = p.planning.alloc_change_id();
        p.planning.changes.push(ChangeRequest {
            id,
            title: "Add a second performance test environment".into(),
            owner: "Release Manager".into(),
            requested_on: Some(chrono::NaiveDate::from_ymd_opt(2026, 11, 10).unwrap()),
            status: ChangeStatus::Proposed,
            budget_impact: 1800.0,
            schedule_impact_days: 0,
            scope: "Run performance tests in parallel to reduce environment contention.".into(),
            task_uid: p
                .tasks
                .iter()
                .find(|t| t.name == "Performance testing")
                .map(|t| t.uid),
            rationale:
                "Provides a short fallback window if the shared test environment is unavailable."
                    .into(),
        });
    }
}

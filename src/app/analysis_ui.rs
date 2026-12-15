//! Planning commands and time-sliced forecasts for both native and browser builds.
use super::{dialogs, item_search::Item, theme::pal, ProjectFcgApp};
use crate::{
    reports,
    simulation::{self, Estimate, Forecast, Options, Run},
    Project,
};
use chrono::NaiveDate;
use egui::{DragValue, Ui};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tool {
    MonteCarlo,
    Quality,
    Scenarios,
    Changes,
    CashFlow,
    Capacity,
    Portfolio,
    Executive,
}
use Tool::*;
impl Tool {
    fn title(self) -> &'static str {
        match self {
            MonteCarlo => "Monte Carlo simulation",
            Quality => "Schedule Health",
            Scenarios => "Scenarios",
            Changes => "Change Register",
            CashFlow => "Cash Flow",
            Capacity => "Capacity",
            Portfolio => "Portfolio",
            Executive => "Executive Report",
        }
    }
    pub fn description(self) -> &'static str {
        match self {
            MonteCarlo => "Forecast a finish date from duration ranges and linked risks.",
            Quality => "Select a finding to go to its task.",
            Scenarios => "Save, compare and restore alternative plans.",
            Changes => "Record scope, budget and schedule decisions.",
            CashFlow => "Review planned costs by month.",
            Capacity => "Compare assigned hours with available hours by month.",
            Portfolio => "Compare the top-level phases and projects in this plan.",
            Executive => "Summarize progress, risks and delivery for stakeholders.",
        }
    }
}

#[derive(Default)]
pub struct Panel {
    pub tab: Option<Tool>,
    options: Options,
    target: String,
    rows: Vec<usize>,
    running: Option<Run>,
    result: Option<Forecast>,
    error: Option<String>,
    findings: Vec<(usize, String)>,
    text: String,
    generation: u64,
    // Keep the live drag out of the document and its undo history.
    draft: Option<(usize, Estimate)>,
}
pub fn open(app: &mut ProjectFcgApp, tool: Tool) {
    if !app.commit_edit() || !app.res_commit_edit() {
        return;
    }
    let mut panel = Panel {
        tab: Some(tool),
        generation: app.history.generation(),
        ..Default::default()
    };
    // Manual calculation must leave the live plan untouched.
    let mut calculated;
    let p = if app.auto_calc {
        &app.project
    } else {
        calculated = app.project.clone();
        crate::schedule(&mut calculated);
        &calculated
    };
    match tool {
        MonteCarlo => {
            panel.target = p
                .calc
                .finish
                .map(crate::model::fmt_date)
                .unwrap_or_default();
            panel.rows = simulation::eligible(p);
        }
        Scenarios | Changes => app.scenarios = Default::default(),
        Quality => {
            panel.findings = reports::quality(p);
            for (i, msg) in &panel.findings {
                panel
                    .text
                    .push_str(&format!("{}  {} — {}\n", i + 1, p.tasks[*i].name, msg));
            }
        }
        CashFlow => panel.text = reports::cash_flow(p),
        Capacity => panel.text = reports::capacity(p),
        Portfolio => panel.text = reports::portfolio(p),
        Executive => panel.text = reports::executive(p),
    }
    app.analysis = panel;
}
pub fn show(app: &mut ProjectFcgApp, ctx: &egui::Context) {
    let Some(tool) = app.analysis.tab else { return };
    if matches!(tool, Changes | Scenarios) {
        return crate::scenarios::show(app, ctx, tool == Changes);
    }
    if app.analysis.generation != app.history.generation() {
        open(app, tool);
    }
    let mut close = false;
    let mut jump = None;
    let mut change = None;
    let panel = &mut app.analysis;
    let keys = dialogs::modal(
        ctx,
        "planning_report",
        tool.title(),
        (ctx.content_rect().width() - 40.).clamp(240., 780.),
        |ui| {
            ui.horizontal_wrapped(|ui| {
                if ui.button("Close").clicked() {
                    close = true;
                }
                if !panel.text.is_empty() && ui.button("Copy report").clicked() {
                    ctx.copy_text(panel.text.clone());
                }
                ui.weak(tool.description());
            });
            ui.separator();
            egui::ScrollArea::both()
                .max_height((ctx.content_rect().height() - 150.).max(110.))
                .show(ui, |ui| match tool {
                    MonteCarlo => change = forecast_ui(ui, panel, &app.project),
                    Quality => {
                        ui.strong(format!("{} findings", panel.findings.len()));
                        for (i, msg) in &panel.findings {
                            if ui
                                .link(format!(
                                    "{}   {}  —  {}",
                                    i + 1,
                                    app.project.tasks[*i].name,
                                    msg
                                ))
                                .clicked()
                            {
                                jump = Some(*i);
                            }
                        }
                    }
                    _ => {
                        ui.add(
                            egui::Label::new(egui::RichText::new(&panel.text).monospace())
                                .extend()
                                .selectable(true),
                        );
                    }
                });
        },
    );
    if close || keys.esc || jump.is_some() {
        app.analysis = Default::default();
    } else if let Some((i, estimate)) = change {
        if app
            .edit_project("Change Monte Carlo estimate", |p| {
                p.tasks[i].estimate = estimate;
                Ok(())
            })
            .is_some()
        {
            app.analysis.generation = app.history.generation();
            app.analysis.result = None;
            app.analysis.error = None;
        }
    }
    if let Some(row) = jump {
        app.go_to_item(Item::Task(row), false, ctx);
    }
}
fn range(ui: &mut Ui, e: &mut Estimate) {
    ui.add(DragValue::new(&mut e.low).range(1..=100).suffix("%"));
    ui.add(DragValue::new(&mut e.high).range(100..=500).suffix("%"));
}
impl Panel {
    fn released_estimate(
        &mut self,
        p: &Project,
        pointer_down: bool,
    ) -> Option<(usize, Option<Estimate>)> {
        if pointer_down {
            return None;
        }
        let (i, estimate) = self.draft.take()?;
        (p.tasks.get(i)?.estimate != Some(estimate)).then_some((i, Some(estimate)))
    }
}

fn forecast_ui(ui: &mut Ui, s: &mut Panel, p: &Project) -> Option<(usize, Option<Estimate>)> {
    let mut change = None;
    let old = s.options;
    ui.add_enabled_ui(s.running.is_none(), |ui|{
        ui.horizontal_wrapped(|ui|{
            ui.label("Trials");
            ui.add(DragValue::new(&mut s.options.trials).range(100..=10000).speed(10));
            ui.label("Seed");
            ui.add(DragValue::new(&mut s.options.seed).range(0..=u32::MAX));
            ui.checkbox(&mut s.options.risks,"Include linked risks");
        });
        ui.horizontal_wrapped(|ui|{
            ui.label("Default low / high");
            range(ui,&mut s.options.fallback);
            ui.weak("100% is the planned remaining duration.");
        });
        let custom=s.rows.iter().filter(|&&i|p.tasks[i].estimate.is_some()).count();
        egui::CollapsingHeader::new(format!("Task estimates   ·   {custom} custom ranges across {} tasks",s.rows.len())).id_salt("estimate_settings").show(ui,|ui|{
            ui.label("Set both values to 100% for a fixed duration. Custom ranges save with the plan.");
            egui::ScrollArea::vertical().max_height(210.).show_rows(ui,26.,s.rows.len(),|ui,rows|{
                for slot in rows{
                    let i=s.rows[slot];
                    let t=&p.tasks[i];
                    ui.push_id(i,|ui|ui.horizontal(|ui|{
                        let mut custom=t.estimate.is_some();
                        let mut e = s.draft.filter(|(row, _)| *row == i)
                            .map(|(_, value)| value).or(t.estimate).unwrap_or(s.options.fallback);
                        ui.checkbox(&mut custom,"Custom");
                        ui.add_enabled_ui(custom,|ui|ui.horizontal(|ui|range(ui,&mut e)));
                        if custom != t.estimate.is_some() {
                            change = Some((i, custom.then_some(e)));
                        } else if custom && (Some(e) != t.estimate || s.draft.is_some_and(|d| d.0 == i)) {
                            s.draft = Some((i, e));
                        }
                        ui.label(format!("{}   {}",i+1,t.name));
                    }));
                }
            });
        });
        ui.collapsing("How the forecast works",|ui|{
            ui.label("Independent triangular samples vary unfinished work around the plan. Completed tasks, milestones and inactive work stay fixed. Each trial recalculates dependencies and calendars without rerunning resource leveling.");
            ui.label("Each open event is sampled once. Its full schedule impact applies to each linked eligible task. Opportunities shorten work and issues are certain. Closed and realized risks are excluded. Avoid counting the same delay in both estimates and risks.");
        });
    });
    // Commit on release even if the pointer has left the row.
    if let Some(edit) = s.released_estimate(p, ui.input(|i| i.pointer.any_down())) {
        change = Some(edit);
    }
    if old != s.options {
        s.result = None;
        s.error = None;
    }
    if let Some(run) = s.running.as_mut() {
        let start = web_time::Instant::now();
        let mut ended = false;
        for _ in 0..32 {
            match run.step() {
                Ok(true) => {
                    ended = true;
                    break;
                }
                Err(e) => {
                    s.error = Some(e);
                    break;
                }
                _ => {}
            }
            if start.elapsed().as_millis() >= 10 {
                break;
            }
        }
        let mut cancel = false;
        ui.horizontal(|ui| {
            cancel = ui.button("Cancel").clicked();
            ui.add(
                egui::ProgressBar::new(run.count() as f32 / s.options.trials as f32)
                    .desired_width(240.)
                    .show_percentage(),
            );
        });
        if cancel || s.error.is_some() {
            s.running = None;
        } else if ended {
            match s.running.take().unwrap().finish() {
                Ok(f) => s.result = Some(f),
                Err(e) => s.error = Some(e),
            }
        }
        ui.ctx().request_repaint();
    } else if ui.button("Run simulation").clicked() {
        s.error = None;
        s.result = None;
        match Run::new(p, s.options) {
            Ok(r) => s.running = Some(r),
            Err(e) => s.error = Some(e),
        }
        ui.ctx().request_repaint();
    }
    if let Some(msg) = &s.error {
        ui.colored_label(ui.visuals().error_fg_color, msg);
    }
    if let Some(f) = &s.result {
        results(ui, p, f, s.options, &mut s.target);
    }
    change
}
fn results(ui: &mut Ui, p: &Project, f: &Forecast, options: Options, target: &mut String) {
    ui.separator();
    let count = f.dates().len();
    let mut summary = format!(
        "{} — {} trials, seed {}, default {}–{}%, {} linked events, {} skipped\n",
        p.title,
        count,
        options.seed,
        options.fallback.low,
        options.fallback.high,
        f.events,
        f.skipped
    );
    ui.horizontal_wrapped(|ui| {
        ui.label("Finish by");
        dialogs::date_field(ui, target, "simulation_target", f.percentile(50));
        match crate::model::parse_date(target, chrono::NaiveTime::MIN) {
            Ok(dt) => {
                let msg = format!("{:.1}% by {}", 100. * f.probability(dt.date()), dt.date());
                summary.push_str(&format!("{msg}\n"));
                ui.strong(msg);
            }
            Err(_) => {
                ui.label("Enter a date.");
            }
        }
    });
    ui.horizontal_wrapped(|ui| {
        for q in [50, 80, 90, 95] {
            let label = format!("P{q}   {}", f.percentile(q));
            summary.push_str(&format!("{label}\n"));
            ui.group(|ui| {
                ui.strong(label);
            })
            .response
            .on_hover_text(format!(
                "At least {q}% of trials finish on or before this date."
            ));
        }
    });
    ui.label(format!(
        "{count} finishes  ·  {} linked events  ·  {} skipped for missing chance or eligible task",
        f.events, f.skipped
    ));
    histogram(ui, f);
    if !f.effects.is_empty() {
        ui.collapsing("Linked risks and opportunities",|ui|{
            ui.label("Mean finish with the event compared to trials without it, in calendar days. Small samples can exaggerate differences.");
            for effect in &f.effects{
                let diff=effect.difference.map(|v|format!("{v:+.1} days")).unwrap_or_else(||"No comparison".into());
                ui.label(format!("{diff}   ·   {} of {count} trials   ·   {}",effect.hits,p.risks[effect.risk].title));
            }
        });
    }
    ui.strong("Most frequently critical");
    summary.push_str("Most frequently critical\n");
    for &(i, n) in f.drivers.iter().filter(|(_, n)| *n > 0).take(5) {
        let row = format!(
            "{:5.1}%   {}",
            100. * n as f64 / count as f64,
            p.tasks[i].name
        );
        ui.label(&row);
        summary.push_str(&format!("{row}\n"));
    }
    for e in &f.effects {
        summary.push_str(&format!(
            "{} occurred in {}/{} trials\n",
            p.risks[e.risk].title, e.hits, count
        ));
    }
    if ui.button("Copy forecast").clicked() {
        ui.ctx().copy_text(summary);
    }
}
fn histogram(ui: &mut Ui, f: &Forecast) {
    let first = f.percentile(0);
    let last = f.percentile(100);
    let days = (last - first).num_days() + 1;
    let step = (days + 39) / 40;
    let mut bins = vec![0usize; ((days + step - 1) / step) as usize];
    for d in f.dates() {
        bins[((*d - first).num_days() / step) as usize] += 1;
    }
    let peak = *bins.iter().max().unwrap() as f32;
    let (rect, resp) = ui.allocate_exact_size(
        egui::vec2(ui.available_width().clamp(220., 720.), 94.),
        egui::Sense::hover(),
    );
    let width = rect.width() / bins.len() as f32;
    let start = |i: usize| -> NaiveDate { first + chrono::Duration::days(i as i64 * step) };
    for (i, &n) in bins.iter().enumerate() {
        let x = rect.left() + i as f32 * width;
        let h = rect.height() * n as f32 / peak;
        let bar =
            egui::Rect::from_min_size(egui::pos2(x, rect.bottom() - h), egui::vec2(width - 1., h));
        ui.painter().rect_filled(
            bar,
            1.,
            if start(i) > f.percentile(80) {
                pal().text_dim
            } else {
                pal().accent
            },
        );
    }
    if let Some(pt) = resp.hover_pos() {
        let i = (((pt.x - rect.left()) / width) as usize).min(bins.len() - 1);
        let end = (start(i + 1) - chrono::Duration::days(1)).min(last);
        resp.on_hover_text(format!(
            "{} – {}\n{} finishes · {:.1}% cumulative",
            start(i),
            end,
            bins[i],
            100. * f.probability(end)
        ));
    }
    ui.weak(format!(
        "Earliest {first}    ·    Latest {last}    ·    {step} calendar day(s) per bar"
    ));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn estimate_drag_commits_only_the_final_value() {
        let p = crate::app::sample::software_release();
        let mut panel = Panel::default();
        for low in (40..90).rev() {
            panel.draft = Some((1, Estimate { low, high: 150 }));
            assert!(panel.released_estimate(&p, true).is_none());
        }
        assert_eq!(
            panel.released_estimate(&p, false),
            Some((1, Some(Estimate { low: 40, high: 150 })))
        );
        assert!(panel.released_estimate(&p, false).is_none());
    }
}

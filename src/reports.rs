//! Human-readable Tier 2 planning reports.
//!
//! These reports use the schedule already computed on `Project`; they do not
//! mutate or reschedule it. Period forecasts are bounded to ten years.

use crate::model::{Project, ResourceType};
use chrono::{Datelike, NaiveDate, NaiveDateTime};
use std::collections::BTreeMap;
use std::fmt::Write;

const MAX_MONTHS: usize = 120;

fn date(dt: Option<NaiveDateTime>) -> String {
    dt.map(|d| d.format("%Y-%m-%d").to_string())
        .unwrap_or_else(|| "—".into())
}

fn money(p: &Project, value: f64) -> String {
    crate::resources::fmt_money(value, &p.settings.currency_symbol)
}

fn months_between(start: NaiveDate, end: NaiveDate) -> Vec<NaiveDate> {
    let first = NaiveDate::from_ymd_opt(start.year(), start.month(), 1).unwrap_or(start);
    let mut months = Vec::new();
    let mut y = first.year();
    let mut m = first.month();
    for _ in 0..MAX_MONTHS {
        let Some(day) = NaiveDate::from_ymd_opt(y, m, 1) else {
            break;
        };
        if day > end {
            break;
        }
        months.push(day);
        if m == 12 {
            y += 1;
            m = 1;
        } else {
            m += 1;
        }
    }
    months
}

fn month_end(day: NaiveDate) -> NaiveDate {
    let (y, m) = if day.month() == 12 {
        (day.year() + 1, 1)
    } else {
        (day.year(), day.month() + 1)
    };
    NaiveDate::from_ymd_opt(y, m, 1).unwrap_or(day)
}

fn issue(out: &mut Vec<(usize, String)>, row: usize, msg: impl Into<String>) {
    out.push((row, msg.into()));
}

/// Schedule-quality findings, keyed by zero-based task row.
pub fn quality(p: &Project) -> Vec<(usize, String)> {
    let mut out = Vec::new();
    let inactive = p.inactive_mask();
    for (row, task) in p.tasks.iter().enumerate() {
        if inactive[row] {
            continue;
        }
        let calc = &task.calc;
        if let Some(conflict) = &calc.conflict {
            issue(&mut out, row, conflict.clone());
        }
        if calc.start.is_none() || calc.finish.is_none() {
            issue(
                &mut out,
                row,
                "No scheduled dates; check dependency cycles, constraints, and calendar.",
            );
            continue;
        }
        if calc.is_summary {
            continue;
        }
        if calc.start > calc.finish {
            issue(
                &mut out,
                row,
                "Finish precedes start; review duration and scheduling mode.",
            );
        }
        if calc.start_slack < 0 || calc.finish_slack < 0 {
            issue(
                &mut out,
                row,
                format!(
                    "Negative slack ({} working minutes); review the constraint, deadline, or predecessor chain.",
                    calc.start_slack.min(calc.finish_slack)
                ),
            );
        }
        if calc.overallocated {
            issue(
                &mut out,
                row,
                "Assigned resource exceeds capacity; move work, reduce units, or add capacity.",
            );
        }
        if let (Some(deadline), Some(finish)) = (task.deadline, calc.finish) {
            if finish > deadline {
                issue(
                    &mut out,
                    row,
                    format!(
                        "Misses deadline {} by {} calendar days; shorten or resequence work, or reset the commitment.",
                        deadline.format("%Y-%m-%d"),
                        (finish.date() - deadline.date()).num_days()
                    ),
                );
            }
        }
        for link in &task.predecessors {
            if p.index_of_uid(link.pred).is_none() {
                issue(
                    &mut out,
                    row,
                    format!(
                        "Predecessor #{} is missing; repair or remove the dependency.",
                        link.pred
                    ),
                );
            }
        }
        if task.percent_complete > 0.0 && task.actual_start.is_none() && task.calc.start.is_some() {
            issue(
                &mut out,
                row,
                "Progress is recorded without an actual start; enter the actual start date.",
            );
        }
        if task.percent_complete >= 100.0 && task.actual_finish.is_none() {
            issue(
                &mut out,
                row,
                "Task is complete without an actual finish; enter the finish date for tracking.",
            );
        }
        if task.percent_complete < 100.0 && task.actual_finish.is_some() {
            issue(
                &mut out,
                row,
                "Actual finish is set while progress is below 100%; reconcile tracking fields.",
            );
        }
        if p.assignments.iter().all(|a| a.task != task.uid)
            && task.duration.minutes > 0
            && task.fixed_cost == 0.0
        {
            issue(
                &mut out,
                row,
                "No resource or fixed cost is assigned; add the planned owner or confirm this is intentionally uncosted.",
            );
        }
    }
    out
}

/// Monthly cost forecast across the scheduled work.
pub fn cash_flow(p: &Project) -> String {
    let mut out = format!("Cash-flow forecast — {}\n", p.title);
    let inactive = p.inactive_mask();
    let Some(start) = p
        .tasks
        .iter()
        .enumerate()
        .filter(|(row, _)| !inactive[*row])
        .map(|(_, t)| t)
        .filter_map(|t| t.calc.start)
        .min()
    else {
        out.push_str("No active scheduled work.\n");
        return out;
    };
    let finish = p
        .tasks
        .iter()
        .enumerate()
        .filter(|(row, _)| !inactive[*row])
        .map(|(_, t)| t)
        .filter_map(|t| t.calc.finish)
        .max()
        .unwrap_or(start);
    let months = months_between(start.date(), finish.date());
    if months.is_empty() {
        out.push_str("No dated forecast periods.\n");
        return out;
    }
    let mut flow: BTreeMap<NaiveDate, f64> = months.iter().map(|&d| (d, 0.0)).collect();
    for (ai, assignment) in p.assignments.iter().enumerate() {
        let Some(task_row) = p.index_of_uid(assignment.task) else {
            continue;
        };
        let task = &p.tasks[task_row];
        if inactive[task_row] || task.calc.is_summary {
            continue;
        }
        let Some(calc) = p.calc.assignments.get(ai) else {
            continue;
        };
        let (Some(a), Some(b)) = (
            calc.start.or(task.calc.start),
            calc.finish.or(task.calc.finish),
        ) else {
            continue;
        };
        let cost = calc.cost;
        if cost.abs() < 0.005 {
            continue;
        }
        let accrue = p
            .resource_index(assignment.resource)
            .map(|r| p.resources[r].accrue)
            .unwrap_or_default();
        match accrue {
            crate::model::Accrue::Start => {
                if let Some(v) =
                    flow.get_mut(&NaiveDate::from_ymd_opt(a.year(), a.month(), 1).unwrap())
                {
                    *v += cost;
                }
            }
            crate::model::Accrue::End => {
                if let Some(v) =
                    flow.get_mut(&NaiveDate::from_ymd_opt(b.year(), b.month(), 1).unwrap())
                {
                    *v += cost;
                }
            }
            crate::model::Accrue::Prorated => {
                if p.resource_index(assignment.resource)
                    .is_some_and(|ri| p.resources[ri].rtype == ResourceType::Work)
                    && assignment.work > 0
                {
                    for (&period, value) in flow.iter_mut() {
                        let lo = period.and_hms_opt(0, 0, 0).unwrap();
                        let hi = month_end(period).and_hms_opt(0, 0, 0).unwrap();
                        let work = p.assignment_work_between(ai, lo, hi);
                        *value += cost * work / assignment.work as f64;
                    }
                    continue;
                }
                let calendar = p
                    .calc
                    .assignment_cal
                    .get(ai)
                    .and_then(|&ci| p.calc.resource_calendars.get(ci))
                    .unwrap_or(&p.calendar);
                let span = calendar.work_between(a, b) as f64;
                if span <= 0.0 {
                    if let Some(v) =
                        flow.get_mut(&NaiveDate::from_ymd_opt(a.year(), a.month(), 1).unwrap())
                    {
                        *v += cost;
                    }
                    continue;
                }
                for (&period, value) in flow.iter_mut() {
                    let lo = a.max(period.and_hms_opt(0, 0, 0).unwrap());
                    let hi = b.min(month_end(period).and_hms_opt(0, 0, 0).unwrap());
                    let work = calendar.work_between(lo, hi).max(0) as f64;
                    *value += cost * work / span;
                }
            }
        }
    }
    // Fixed task costs are forecast evenly over their scheduled span.
    for (task_row, task) in p
        .tasks
        .iter()
        .enumerate()
        .filter(|(row, t)| !inactive[*row] && t.fixed_cost.abs() >= 0.005)
    {
        let (Some(a), Some(b)) = (task.calc.start, task.calc.finish) else {
            continue;
        };
        let calendar = p.scheduled_duration_calendar(task_row);
        let span = calendar.work_between(a, b) as f64;
        if span <= 0.0 {
            if let Some(v) = flow.get_mut(&NaiveDate::from_ymd_opt(a.year(), a.month(), 1).unwrap())
            {
                *v += task.fixed_cost;
            }
            continue;
        }
        for (&period, value) in flow.iter_mut() {
            let lo = a.max(period.and_hms_opt(0, 0, 0).unwrap());
            let hi = b.min(month_end(period).and_hms_opt(0, 0, 0).unwrap());
            let work = calendar.work_between(lo, hi).max(0) as f64;
            *value += task.fixed_cost * work / span;
        }
    }
    let total: f64 = flow.values().sum();
    let _ = writeln!(
        out,
        "Scheduled span: {} to {}",
        date(Some(start)),
        date(Some(finish))
    );
    let _ = writeln!(out, "Period       Forecast");
    for (month, cost) in &flow {
        let _ = writeln!(out, "{}  {}", month.format("%Y-%m"), money(p, *cost));
    }
    let _ = writeln!(out, "Total        {}", money(p, total));
    if months
        .last()
        .is_some_and(|m| month_end(*m) <= finish.date())
    {
        let _ = writeln!(
            out,
            "Forecast continues beyond the 120-month display limit."
        );
    }
    out
}

/// Monthly resource demand, available hours, and capacity peaks.
pub fn capacity(p: &Project) -> String {
    let mut out = format!("Resource capacity forecast — {}\n", p.title);
    let inactive = p.inactive_mask();
    let scheduled = p
        .assignments
        .iter()
        .enumerate()
        .filter_map(|(ai, a)| {
            let ti = p.index_of_uid(a.task)?;
            let task = &p.tasks[ti];
            if inactive[ti] || task.calc.is_summary {
                return None;
            }
            let ri = p.resource_index(a.resource)?;
            if p.resources[ri].rtype != ResourceType::Work {
                return None;
            }
            let calc = p.calc.assignments.get(ai)?;
            Some((
                ai,
                ti,
                ri,
                calc.start.or(task.calc.start)?,
                calc.finish.or(task.calc.finish)?,
            ))
        })
        .collect::<Vec<_>>();
    if scheduled.is_empty() {
        out.push_str("No scheduled work-resource assignments.\n");
        return out;
    }
    let first = scheduled.iter().map(|x| x.3.date()).min().unwrap();
    let last = scheduled.iter().map(|x| x.4.date()).max().unwrap();
    let months = months_between(first, last);
    let mut any_issue = false;
    for (ri, resource) in p
        .resources
        .iter()
        .enumerate()
        .filter(|(_, r)| r.rtype == ResourceType::Work)
    {
        let assignments: Vec<_> = scheduled.iter().filter(|x| x.2 == ri).collect();
        if assignments.is_empty() {
            continue;
        }
        let resource_calendar = resource.effective_calendar(&p.calendar);
        let _ = writeln!(
            out,
            "{} (capacity {:.0}%)",
            resource.name,
            resource.max_units * 100.0
        );
        for month in &months {
            let end = month_end(*month);
            let month_start = month.and_hms_opt(0, 0, 0).unwrap();
            let month_finish = end.and_hms_opt(0, 0, 0).unwrap();
            let mut events: Vec<(NaiveDateTime, f64)> = Vec::new();
            let mut allocated_minutes = 0.0;
            for (ai, ti, _, a, b) in &assignments {
                allocated_minutes += p.assignment_work_between(*ai, month_start, month_finish);
                if b > a {
                    if *b <= month_start || *a >= month_finish {
                        continue;
                    }
                    for (from, until, units) in
                        p.bookings(*ai, *ti, p.assignment_calendar(*ai, ri), *a, *b)
                    {
                        let from = from.max(month_start);
                        let until = until.min(month_finish);
                        if until > from {
                            events.push((from, units));
                            events.push((until, -units));
                        }
                    }
                }
            }
            let available_minutes = resource_calendar.work_between(month_start, month_finish)
                as f64
                * resource.max_units;
            if events.is_empty() && allocated_minutes <= 0.0 && available_minutes <= 0.0 {
                continue;
            }
            events.sort_by_key(|e| (e.0, e.1.total_cmp(&0.0)));
            let mut load = 0.0f64;
            let mut peak = 0.0f64;
            for (_, delta) in events {
                load += delta;
                peak = peak.max(load);
            }
            let over =
                peak > resource.max_units + 1e-6 || allocated_minutes > available_minutes + 1.0;
            let _ = writeln!(
                out,
                "  {}  allocated {:.1}h / available {:.1}h; peak {:.0}% / {:.0}%{}",
                month.format("%Y-%m"),
                allocated_minutes / 60.0,
                available_minutes / 60.0,
                peak * 100.0,
                resource.max_units * 100.0,
                if over {
                    any_issue = true;
                    "  OVER CAPACITY — move work or add capacity"
                } else {
                    ""
                }
            );
        }
    }
    if months.last().is_some_and(|m| month_end(*m) <= last) {
        out.push_str("Display is limited to the first 120 months.\n");
    }
    if !any_issue {
        out.push_str("No monthly capacity peaks exceed resource limits.\n");
    }
    out
}

/// Top-level schedule summary with one line per portfolio component.
pub fn portfolio(p: &Project) -> String {
    let mut out = format!("Portfolio — {}\n", p.title);
    let inactive = p.inactive_mask();
    let roots = p
        .tasks
        .iter()
        .enumerate()
        .filter(|(i, _)| !inactive[*i] && p.parent_of(*i).is_none())
        .collect::<Vec<_>>();
    if roots.is_empty() {
        out.push_str("No top-level tasks.\n");
        return out;
    }
    let _ = writeln!(
        out,
        "Top-level summary                        Start       Finish      Progress       Cost       Status"
    );
    for (i, task) in roots {
        let descendants = i..p.subtree_end(i);
        let active_leaves = descendants
            .clone()
            .filter(|&r| !inactive[r] && !p.tasks[r].calc.is_summary)
            .count();
        let critical = descendants
            .filter(|&r| !inactive[r] && !p.tasks[r].calc.is_summary && p.tasks[r].calc.critical)
            .count();
        let _ = writeln!(
            out,
            "{:<40} {:<11} {:<11} {:>5.1}%  {:>11}  {}{}",
            task.name,
            date(task.calc.start),
            date(task.calc.finish),
            task.calc.percent_complete,
            money(p, task.calc.cost),
            task.calc.status.label(),
            if critical > 0 {
                format!("; {critical}/{active_leaves} critical")
            } else {
                String::new()
            }
        );
    }
    let _ = writeln!(
        out,
        "Project finish: {}   Total cost: {}",
        date(p.calc.finish),
        money(p, p.calc.total_cost)
    );
    out
}

/// Executive report with decisions and near-term schedule risks.
pub fn executive(p: &Project) -> String {
    let issues = quality(p);
    let inactive = p.inactive_mask();
    let active = p
        .tasks
        .iter()
        .enumerate()
        .filter(|(i, t)| !inactive[*i] && !t.calc.is_summary)
        .map(|(_, t)| t)
        .collect::<Vec<_>>();
    let complete = active
        .iter()
        .filter(|t| t.percent_complete >= 100.0)
        .count();
    let critical = active.iter().filter(|t| t.calc.critical).count();
    let overallocated = active.iter().filter(|t| t.calc.overallocated).count();
    let late = active.iter().filter(|t| t.calc.late).count();
    let mut out = format!("Executive report — {}\n", p.title);
    let _ = writeln!(
        out,
        "Manager: {}   Status date: {}",
        if p.manager.is_empty() {
            "Unassigned"
        } else {
            &p.manager
        },
        date(Some(p.status_or_now()))
    );
    let _ = writeln!(
        out,
        "Start: {}   Forecast finish: {}",
        date(Some(p.start)),
        date(p.calc.finish)
    );
    let _ = writeln!(
        out,
        "Progress: {}/{} tasks complete ({:.1}%)   Cost forecast: {}",
        complete,
        active.len(),
        if active.is_empty() {
            0.0
        } else {
            complete as f64 * 100.0 / active.len() as f64
        },
        money(p, p.calc.total_cost)
    );
    let _ = writeln!(
        out,
        "Critical tasks: {critical}   Late tasks: {late}   Overallocated tasks: {overallocated}   Quality findings: {}",
        issues.len()
    );
    let mut risks = p
        .risks
        .iter()
        .filter(|r| r.status.is_active())
        .collect::<Vec<_>>();
    risks.sort_by(|a, b| p.risk_score(b).total_cmp(&p.risk_score(a)));
    let proposed = p
        .planning
        .changes
        .iter()
        .filter(|c| c.status == crate::scenarios::ChangeStatus::Proposed)
        .count();
    let _ = writeln!(
        out,
        "Open register items: {}   Changes awaiting decision: {proposed}",
        risks.len()
    );
    for risk in risks.into_iter().take(3) {
        let _ = writeln!(out, "- {}   {}   {}", risk.key(), risk.title, risk.owner);
    }
    out.push_str("\nPriority actions\n");
    let mut actions = Vec::<(NaiveDateTime, String)>::new();
    for (row, problem) in &issues {
        let task = &p.tasks[*row];
        let when = task.calc.start.unwrap_or(p.start);
        actions.push((when, format!("#{} {} — {}", task.uid, task.name, problem)));
    }
    actions.sort_by_key(|a| a.0);
    if actions.is_empty() {
        out.push_str("No schedule-quality actions identified.\n");
    }
    for (_, action) in actions.into_iter().take(12) {
        let _ = writeln!(out, "- {action}");
    }
    if issues.len() > 12 {
        let _ = writeln!(
            out,
            "- {} more findings are listed in the schedule quality report.",
            issues.len() - 12
        );
    }
    out
}

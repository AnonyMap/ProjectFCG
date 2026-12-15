//! Read-only MPP14 adapter. The decoder is mpp-reader (LGPL-3.0-or-later).
use crate::{
    calendar::{Calendar, CalendarException, Shift},
    duration::{DurUnit, Lag},
    model::*,
};
use chrono::{NaiveDate, NaiveDateTime};
use mpp_reader as m;
use std::collections::HashMap;

fn date(d: m::DateTime) -> Option<NaiveDateTime> {
    NaiveDate::from_ymd_opt(d.year, d.month.into(), d.day.into())?.and_hms_opt(
        d.hour.into(),
        d.minute.into(),
        d.second.into(),
    )
}
fn shifts(periods: &[m::WorkPeriod]) -> Vec<Shift> {
    periods
        .iter()
        .map(|v| {
            let start = u32::from(v.from.hour) * 60 + u32::from(v.from.minute);
            Shift::new(
                start,
                start
                    .saturating_add(v.duration.as_minutes().round() as u32)
                    .min(1440),
            )
        })
        .filter(|s| s.start < s.end)
        .collect()
}
fn calendar(c: &m::Calendar, mut base: Calendar) -> Calendar {
    if let Some(name) = &c.name {
        base.name = name.clone();
    }
    for day in &c.week {
        // mpp-reader resolves the working periods even on inherited days.
        base.week[(day.weekday as usize + 6) % 7] = if day.working {
            shifts(&day.periods)
        } else {
            vec![]
        };
    }
    for ex in &c.exceptions {
        if let (Some(start), Some(end)) = (date(ex.from), date(ex.to)) {
            base.exceptions.push(CalendarException {
                name: ex.name.clone().unwrap_or_default(),
                start: start.date(),
                end: end.date(),
                shifts: if ex.working {
                    shifts(&ex.periods)
                } else {
                    vec![]
                },
            });
        }
    }
    base
}
pub fn read(bytes: &[u8]) -> Result<(Project, String), String> {
    let decoded = m::read(bytes)
        .map_err(|e| format!("Cannot import MPP14: {e}. Try exporting Microsoft Project XML."))?;
    let mut source = decoded.project;
    let props = &source.properties;
    let start = props
        .start
        .and_then(date)
        .or_else(|| {
            source
                .tasks
                .iter()
                .filter_map(|t| t.start.and_then(date))
                .min()
        })
        .unwrap_or_else(|| chrono::Local::now().naive_local());
    let mut p = Project::new(start.date());
    p.calendar_id = crate::io::imported_calendar_id(bytes);
    p.start = start;
    p.title = props
        .title
        .clone()
        .or_else(|| source.tasks.iter().find(|t| t.id.0 == 0)?.name.clone())
        .unwrap_or_else(|| "Imported project".into());
    p.manager = props.manager.clone().unwrap_or_default();
    if props.schedule_from == Some(m::ScheduleFrom::Finish) {
        p.finish_date = props.finish.and_then(date);
    }
    let units = source.time_conversion();
    p.settings.durations.minutes_per_day = units.minutes_per_day as i64;
    p.settings.durations.minutes_per_week = units.minutes_per_week as i64;
    p.settings.durations.days_per_month = units.days_per_month as i64;
    let mut calendars = HashMap::new();
    let resolved = |c: &m::Calendar| {
        let base = c
            .base
            .and_then(|id| source.calendar(id))
            .map(|b| calendar(b, Calendar::standard()))
            .unwrap_or_else(Calendar::standard);
        calendar(c, base)
    };
    for c in &source.calendars {
        let cal = resolved(c);
        if Some(c.id) == props.calendar {
            p.calendar = cal;
        } else if c.resource.is_none() {
            let uid = p.calendars.len() as u32 + 2;
            calendars.insert(c.id, uid);
            p.calendars.push(BaseCalendar { uid, calendar: cal });
        }
    }
    for r in &source.resources {
        if r.id.0 <= 0 {
            continue;
        }
        let mut local = Resource {
            uid: r.id.0 as u32,
            name: r.name.clone().unwrap_or_default(),
            initials: r.initials.clone().unwrap_or_default(),
            material_label: r.material_label.clone().unwrap_or_default(),
            group: r.group.clone().unwrap_or_default(),
            email: r.email.clone().unwrap_or_default(),
            rtype: match r.kind {
                Some(m::ResourceKind::Cost) => ResourceType::Cost,
                Some(m::ResourceKind::Material) => ResourceType::Material,
                _ => ResourceType::Work,
            },
            max_units: r.max_units.map_or(1., |u| u.as_fraction()),
            std_rate: r.standard_rate.map_or(0., |x| x.as_major_units_per_hour()),
            ovt_rate: r.overtime_rate.map_or(0., |x| x.as_major_units_per_hour()),
            cost_per_use: r.cost_per_use.map_or(0., |x| x.as_major_units()),
            accrue: match r.accrue_at {
                Some(m::Accrual::Start) => Accrue::Start,
                Some(m::Accrual::End) => Accrue::End,
                _ => Accrue::Prorated,
            },
            ..Default::default()
        };
        if let Some(c) = r.calendar.and_then(|id| source.calendar(id)) {
            let cal = resolved(c);
            local.independent_calendar = true;
            local.week = Some(cal.week);
            local.exceptions = cal.exceptions;
        }
        p.resources.push(local);
    }
    source
        .tasks
        .sort_by_key(|t| t.display_id.unwrap_or(i32::MAX));
    for t in &source.tasks {
        if t.id.0 <= 0 {
            continue;
        }
        let mode = if t.scheduling == Some(m::Scheduling::Manual) {
            TaskMode::Manual
        } else {
            TaskMode::Auto
        };
        let mut task = Task::new(
            t.id.0 as u32,
            t.name.as_deref().unwrap_or(""),
            mode,
            &p.settings.durations,
        );
        task.outline_level = u32::from(t.outline_level.unwrap_or(1)).max(1);
        task.manual_start = t.start.and_then(date);
        task.actual_start = t.actual_start.and_then(date);
        task.actual_finish = t.actual_finish.and_then(date);
        task.deadline = t.deadline.and_then(date);
        task.percent_complete = t.percent_complete.map_or(0., |v| v.as_f64());
        task.active = t.active.unwrap_or(true);
        task.milestone = t.milestone.unwrap_or(false);
        task.notes = t
            .notes
            .as_ref()
            .and_then(|n| n.text.clone())
            .unwrap_or_default();
        task.effort_driven = t.effort_driven.unwrap_or(false);
        task.calendar = t.calendar.and_then(|id| calendars.get(&id).copied());
        task.task_type = match t.task_type {
            Some(m::TaskType::FixedDuration) => TaskType::FixedDuration,
            Some(m::TaskType::FixedWork) => TaskType::FixedWork,
            _ => TaskType::FixedUnits,
        };
        if let Some(d) = &t.duration {
            task.duration.minutes = d.as_minutes().round() as i64;
            task.duration.elapsed = d.unit.elapsed;
            task.duration.estimated = d.estimated;
        }
        if let Some(c) = &t.constraint {
            use m::ConstraintKind::*;
            task.constraint = match c.kind {
                MustStartOn | StartOn => ConstraintType::MSO,
                MustFinishOn | FinishOn => ConstraintType::MFO,
                StartNoEarlierThan => ConstraintType::SNET,
                StartNoLaterThan => ConstraintType::SNLT,
                FinishNoEarlierThan => ConstraintType::FNET,
                FinishNoLaterThan => ConstraintType::FNLT,
                AsLateAsPossible => ConstraintType::ALAP,
                _ => ConstraintType::ASAP,
            };
            task.constraint_date = c.date.and_then(date);
        }
        p.tasks.push(task);
    }
    let mut skipped = 0;
    for rel in &source.relations {
        let kind = match rel.kind {
            m::RelationKind::FinishToFinish => LinkType::FF,
            m::RelationKind::StartToFinish => LinkType::SF,
            m::RelationKind::StartToStart => LinkType::SS,
            m::RelationKind::FinishToStart => LinkType::FS,
            _ => {
                skipped += 1;
                continue;
            }
        };
        if let (Some(_), Some(to)) = (
            p.index_of_uid(rel.from.0 as u32),
            p.index_of_uid(rel.to.0 as u32),
        ) {
            p.tasks[to].predecessors.push(Link {
                pred: rel.from.0 as u32,
                kind,
                lag: Lag::Time {
                    minutes: rel.lag.as_minutes().round() as i64,
                    unit: DurUnit::Minute,
                    elapsed: rel.lag.unit.elapsed,
                },
            });
        } else {
            skipped += 1;
        }
    }
    for a in &source.assignments {
        let task = a.task.0 as u32;
        let resource = a.resource.0 as u32;
        let (Some(row), Some(ri)) = (p.index_of_uid(task), p.resource_index(resource)) else {
            skipped += 1;
            continue;
        };
        let units = a.units.map_or(1., |u| u.as_fraction());
        let work = if p.resources[ri].rtype == ResourceType::Work {
            a.work
                .map_or(p.tasks[row].duration.minutes as f64 * units, |w| {
                    w.as_minutes()
                })
                .round() as i64
        } else {
            0
        };
        p.assignments.push(Assignment {
            overtime: a
                .overtime_work
                .map_or(0, |w| w.as_minutes().round() as i64)
                .clamp(0, work.max(0)),
            contour: Default::default(),
            task,
            resource,
            units,
            work,
            cost: if p.resources[ri].rtype == ResourceType::Cost {
                a.cost.map_or(0., |v| v.as_major_units())
            } else {
                0.
            },
        });
    }
    p.next_res_uid = p.resources.iter().map(|r| r.uid).max().unwrap_or(0) + 1;
    p.sanitize();
    p.repair_calendars();
    crate::schedule(&mut p);
    let mut report=format!("Imported {} tasks, {} resources and {} assignments. Skipped {skipped} links or assignments.\n\nReview recalculated dates and costs. Baselines, custom fields, fixed costs, complex calendars and timephased edits may be missing. Save as .pfcg to keep this copy.",p.tasks.len(),p.resources.len(),p.assignments.len());
    let mut diagnostics = std::collections::BTreeMap::new();
    for d in decoded.diagnostics {
        *diagnostics.entry(d.message).or_insert(0u64) += u64::from(d.occurrences);
    }
    for (message, count) in diagnostics {
        report.push_str(&format!("\n• {} ({} occurrences)", message, count));
    }
    Ok((p, report))
}

#[test]
fn resolved_inherited_days_override_project_working_time() {
    let resource = m::Calendar {
        id: m::CalendarId(2),
        base: Some(m::CalendarId(1)),
        resource: Some(m::ResourceId(3)),
        name: None,
        guid: None,
        week: vec![m::CalendarDay {
            weekday: m::Weekday::Monday,
            inherited: true,
            working: false,
            periods: vec![],
        }],
        exceptions: vec![],
        work_weeks: vec![],
        extended: Default::default(),
    };
    let base = Calendar::standard();
    assert!(!base.week[0].is_empty());
    let imported = calendar(&resource, base);
    assert!(imported.week[0].is_empty());
    assert!(!imported.week[1].is_empty());
}

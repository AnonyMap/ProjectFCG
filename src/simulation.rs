//! Seeded schedule simulations. Each trial runs the normal scheduler on a private copy.
use serde::{Deserialize, Serialize};

/// Optimistic and pessimistic durations as percentages of remaining duration.
#[derive(Clone, Copy, PartialEq, Debug, Serialize, Deserialize)]
pub struct Estimate {
    pub low: u16,
    pub high: u16,
}

use crate::{
    risks::{RiskKind, RiskLink, RiskStatus},
    schedule, Project,
};
use chrono::NaiveDate;
use std::collections::HashMap;

impl Estimate {
    pub(crate) fn valid(self) -> bool {
        (1..=100).contains(&self.low) && (100..=500).contains(&self.high)
    }
    fn sample(self, u: f64) -> f64 {
        let a = self.low as f64 / 100.;
        let b = self.high as f64 / 100.;
        if u * (b - a) < 1. - a {
            a + (u * (b - a) * (1. - a)).sqrt()
        } else {
            b - ((1. - u) * (b - a) * (b - 1.)).sqrt()
        }
    }
}
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Options {
    pub trials: usize,
    pub seed: u64,
    pub fallback: Estimate,
    pub risks: bool,
}
impl Default for Options {
    fn default() -> Self {
        Self {
            trials: 1000,
            seed: 42,
            fallback: Estimate { low: 90, high: 125 },
            risks: true,
        }
    }
}
pub fn eligible(p: &Project) -> Vec<usize> {
    let inactive = p.inactive_mask();
    p.tasks
        .iter()
        .enumerate()
        .filter(|(i, t)| {
            !inactive[*i]
                && !t.calc.is_summary
                && !t.milestone
                && t.duration.minutes > 0
                && t.percent_complete < 100.
                && t.actual_finish.is_none()
        })
        .map(|(i, _)| i)
        .collect()
}

// SplitMix64, top 53 bits converted to a uniform value in [0,1).
fn uniform(state: &mut u64) -> f64 {
    *state = state.wrapping_add(0x9e3779b97f4a7c15);
    let mut x = *state;
    x = (x ^ (x >> 30)).wrapping_mul(0xbf58476d1ce4e5b9);
    x = (x ^ (x >> 27)).wrapping_mul(0x94d049bb133111eb);
    ((x ^ (x >> 31)) >> 11) as f64 / 9007199254740992.
}
struct Event {
    risk: usize,
    hits: usize,
    observed_days: i64,
    occurred: bool,
    probability: f64,
    days: f64,
    slots: Vec<usize>,
}
pub struct Run {
    base: Project,
    options: Options,
    state: u64,
    // Separate streams keep the duration samples identical when toggling events.
    event_state: u64,
    rows: Vec<usize>,
    events: Vec<Event>,
    pub skipped: usize,
    critical: Vec<usize>,
    dates: Vec<NaiveDate>,
}
impl Run {
    pub fn new(p: &Project, options: Options) -> Result<Self, String> {
        if !(1..=10000).contains(&options.trials) || !options.fallback.valid() {
            return Err("Check the trial count and duration range.".into());
        }
        if p.finish_date.is_some() {
            return Err("Choose scheduling from the project start in Project Information to forecast a finish.".into());
        }
        let mut base = p.clone();
        base.planning = Default::default();
        schedule(&mut base);
        if let Some(e) = base.calc.errors.first() {
            return Err(e.clone());
        }
        let rows = eligible(&base);
        if rows.is_empty() {
            return Err(
                "Add an active, unfinished task with a duration to forecast delivery.".into(),
            );
        }
        let mut slots = HashMap::new();
        for (slot, &i) in rows.iter().enumerate() {
            let t = &base.tasks[i];
            if t.estimate.is_some_and(|e| !e.valid()) {
                return Err(format!("Check the duration range on task {}.", i + 1));
            }
            slots.insert(t.uid, slot);
        }
        let mut skipped = 0;
        let mut events = vec![];
        if options.risks {
            for (risk, r) in base.risks.iter().enumerate() {
                if !r.status.is_active()
                    || r.status == RiskStatus::Realized
                    || !r.schedule_days.is_finite()
                    || r.schedule_days <= 0.
                {
                    continue;
                }
                let mut affected: Vec<_> = r
                    .links
                    .iter()
                    .filter_map(|link| match link {
                        RiskLink::Task(id) => slots.get(id).copied(),
                        _ => None,
                    })
                    .collect();
                affected.sort_unstable();
                affected.dedup();
                let probability = base.risk_probability(r);
                if affected.is_empty() || probability <= 0. {
                    skipped += 1;
                    continue;
                }
                events.push(Event {
                    risk,
                    hits: 0,
                    observed_days: 0,
                    occurred: false,
                    probability,
                    days: if r.kind == RiskKind::Opportunity {
                        -r.schedule_days
                    } else {
                        r.schedule_days
                    },
                    slots: affected,
                });
            }
        }
        Ok(Self {
            base,
            options,
            state: options.seed,
            event_state: options.seed ^ 0x61c8864680b583eb,
            events,
            skipped,
            critical: vec![0; rows.len()],
            rows,
            dates: vec![],
        })
    }
    pub fn count(&self) -> usize {
        self.dates.len()
    }
    pub fn event_count(&self) -> usize {
        self.events.len()
    }
    /// One independent trial. An interrupted run never changes the user's document.
    pub fn step(&mut self) -> Result<bool, String> {
        if self.count() >= self.options.trials {
            return Ok(true);
        }
        let mut p = self.base.clone();
        let mut days = vec![0.; self.rows.len()];
        for event in &mut self.events {
            event.occurred = uniform(&mut self.event_state) < event.probability;
            if event.occurred {
                for &slot in &event.slots {
                    days[slot] += event.days;
                }
            }
        }
        for (slot, &i) in self.rows.iter().enumerate() {
            let t = &p.tasks[i];
            let mut d = t.duration;
            let done = (t.percent_complete / 100.).clamp(0., 1.) * d.minutes as f64;
            let factor = t
                .estimate
                .unwrap_or(self.options.fallback)
                .sample(uniform(&mut self.state));
            let day = if d.elapsed {
                1440
            } else {
                p.settings.durations.minutes_per_day
            };
            let remaining = ((d.minutes as f64 - done) * factor + days[slot] * day as f64).max(0.);
            d.minutes = ((done + remaining).round() as i64).max(1);
            if d.minutes != t.duration.minutes {
                p.set_duration(i, d)?;
            }
        }
        schedule(&mut p);
        if let Some(e) = p.calc.errors.first() {
            return Err(e.clone());
        }
        let date = p.calc.finish.ok_or("No scheduled finish.")?.date();
        self.dates.push(date);
        for e in self.events.iter_mut().filter(|e| e.occurred) {
            e.hits += 1;
            e.observed_days += (date - self.base.start.date()).num_days();
        }
        for (slot, &i) in self.rows.iter().enumerate() {
            self.critical[slot] += usize::from(p.tasks[i].calc.critical);
        }
        Ok(self.count() == self.options.trials)
    }
    pub fn finish(mut self) -> Result<Forecast, String> {
        while !self.step()? {}
        self.dates.sort_unstable();
        let mut drivers: Vec<_> = self.rows.into_iter().zip(self.critical).collect();
        drivers.sort_by_key(|&(_, n)| std::cmp::Reverse(n));
        let total: i64 = self
            .dates
            .iter()
            .map(|d| (*d - self.base.start.date()).num_days())
            .sum();
        let mut effects: Vec<_> = self
            .events
            .iter()
            .map(|e| {
                let misses = self.dates.len() - e.hits;
                let difference = (misses > 0 && e.hits > 0).then(|| {
                    e.observed_days as f64 / e.hits as f64
                        - (total - e.observed_days) as f64 / misses as f64
                });
                Effect {
                    risk: e.risk,
                    hits: e.hits,
                    difference,
                }
            })
            .collect();
        effects.sort_by(|a, b| {
            b.difference
                .unwrap_or_default()
                .abs()
                .total_cmp(&a.difference.unwrap_or_default().abs())
        });
        Ok(Forecast {
            effects,
            dates: self.dates,
            drivers,
            events: self.events.len(),
            skipped: self.skipped,
        })
    }
}
#[derive(Debug, PartialEq)]
pub struct Effect {
    pub risk: usize,
    pub hits: usize,
    /// Mean finish in trials with the event minus mean finish without it (calendar days).
    pub difference: Option<f64>,
}
#[derive(Debug, PartialEq)]
pub struct Forecast {
    pub effects: Vec<Effect>,
    dates: Vec<NaiveDate>,
    /// Task row and number of trials in which the scheduler marked it critical.
    pub drivers: Vec<(usize, usize)>,
    pub events: usize,
    pub skipped: usize,
}
impl Forecast {
    pub fn dates(&self) -> &[NaiveDate] {
        &self.dates
    }
    pub fn percentile(&self, p: usize) -> NaiveDate {
        self.dates[(self.dates.len() * p.min(100))
            .div_ceil(100)
            .saturating_sub(1)]
    }
    pub fn probability(&self, by: NaiveDate) -> f64 {
        self.dates.partition_point(|&d| d <= by) as f64 / self.dates.len() as f64
    }
}

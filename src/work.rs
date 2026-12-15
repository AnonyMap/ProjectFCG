//! Pauses are measured on the working clock, relative to productive
//! duration. A moved task keeps the same pattern of work and pauses.
use crate::{calendar::Calendar, model::Task, Project};
use chrono::NaiveDateTime as Date;
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[repr(u8)]
pub enum Contour {
    #[default]
    Flat,
    BackLoaded,
    FrontLoaded,
    DoublePeak,
    EarlyPeak,
    LatePeak,
    Bell,
    Turtle,
}
impl Contour {
    pub const ALL: [Self; 8] = [
        Self::Flat,
        Self::BackLoaded,
        Self::FrontLoaded,
        Self::DoublePeak,
        Self::EarlyPeak,
        Self::LatePeak,
        Self::Bell,
        Self::Turtle,
    ];
    pub fn label(self) -> &'static str {
        [
            "Flat",
            "Back loaded",
            "Front loaded",
            "Double peak",
            "Early peak",
            "Late peak",
            "Bell",
            "Turtle",
        ][self as usize]
    }
    // Relative load per eighth of the active span, normalized below to
    // conserve total minutes even when a bucket is less than a minute.
    fn weights(self) -> &'static [i64] {
        match self {
            Self::Flat => &[1],
            Self::BackLoaded => &[1, 2, 3, 4, 5, 6, 7, 8],
            Self::FrontLoaded => &[8, 7, 6, 5, 4, 3, 2, 1],
            Self::DoublePeak => &[2, 6, 5, 2, 2, 5, 6, 2],
            Self::EarlyPeak => &[4, 8, 7, 6, 4, 3, 2, 1],
            Self::LatePeak => &[1, 2, 3, 4, 6, 7, 8, 4],
            Self::Bell => &[1, 2, 5, 8, 8, 5, 2, 1],
            Self::Turtle => &[2, 4, 5, 5, 5, 5, 4, 2],
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Pause {
    pub after: i64,
    pub gap: i64,
}

// Remove pauses from a working-clock reading, including a partly elapsed gap.
pub fn productive(mut clock: i64, pauses: &[Pause]) -> i64 {
    for p in pauses {
        if clock <= p.after {
            break;
        }
        if p.after > 0 && p.gap > 0 {
            clock -= (clock - p.after).min(p.gap);
        }
    }
    clock
}

impl Task {
    pub fn span_minutes(&self, work: i64) -> i64 {
        if self.duration.elapsed {
            return work;
        }
        self.pauses
            .iter()
            .filter(|p| p.after > 0 && p.after < work)
            .fold(work, |v, p| v.saturating_add(p.gap))
    }

    /// Productive offsets and actual working clock offsets of each segment.
    fn segments(&self, span: i64) -> Vec<(i64, i64, i64)> {
        let mut pieces = vec![];
        let (mut from, mut delay) = (0, 0i64);
        if !self.duration.elapsed {
            for p in &self.pauses {
                if p.after > from && p.after < span && p.gap > 0 {
                    pieces.push((from, p.after, delay));
                    from = p.after;
                    delay = delay.saturating_add(p.gap);
                }
            }
        }
        pieces.push((from, span, delay));
        pieces
    }
}

impl Project {
    pub fn set_pauses(&mut self, row: usize, text: &str) -> Result<(), String> {
        let mut pauses = vec![];
        let task = &self.tasks[row];
        if !text.trim().is_empty() {
            if self.is_summary(row) || task.duration.elapsed {
                return Err("Split a working-time subtask.".into());
            }
            let mut last = 0;
            let mut total = task.duration.minutes;
            for pair in text.split(',') {
                let (at, gap) = pair
                    .split_once('+')
                    .ok_or("Enter pauses as 2d + 1d, 4d + 2h.")?;
                let (a, b) = (
                    self.parse_duration(at.trim())?,
                    self.parse_duration(gap.trim())?,
                );
                if a.elapsed
                    || b.elapsed
                    || a.minutes <= last
                    || a.minutes >= task.duration.minutes
                    || b.minutes <= 0
                {
                    return Err("Enter increasing work offsets inside the task and positive working-time gaps.".into());
                }
                total = total.saturating_add(b.minutes);
                if total > crate::duration::MAX_MINUTES {
                    return Err("Task including pauses is too long.".into());
                }
                last = a.minutes;
                pauses.push(Pause {
                    after: last,
                    gap: b.minutes,
                });
            }
        }
        self.tasks[row].pauses = pauses;
        Ok(())
    }
    /// Bar segments and the fraction completed in each.
    pub fn bar_segments(&self, row: usize) -> Vec<(Date, Date, f32)> {
        let t = &self.tasks[row];
        let (Some(s), Some(f)) = (t.calc.start, t.calc.finish) else {
            return vec![];
        };
        let pct = (t.calc.percent_complete / 100.).clamp(0., 1.);
        if t.calc.is_summary || t.pauses.is_empty() || t.duration.minutes <= 0 {
            return vec![(s, f, pct as f32)];
        }
        let cal = self.scheduled_duration_calendar(row);
        let span = t.duration.minutes;
        t.segments(span)
            .into_iter()
            .map(|(a, b, g)| {
                let start = if a == 0 {
                    s
                } else {
                    cal.next_working_start(cal.add_work(s, a + g))
                };
                let end = if b == span { f } else { cal.add_work(s, b + g) };
                (
                    start,
                    end,
                    ((pct * span as f64 - a as f64) / (b - a) as f64).clamp(0., 1.) as f32,
                )
            })
            .collect()
    }

    /// (start, finish, units). Shared by usage, peak load and leveling.
    pub(crate) fn bookings(
        &self,
        ai: usize,
        ti: usize,
        cal: &Calendar,
        start: Date,
        finish: Date,
    ) -> Vec<(Date, Date, f64)> {
        let a = &self.assignments[ai];
        let t = &self.tasks[ti];
        if finish <= start {
            return vec![];
        }
        if (t.pauses.is_empty() && a.contour == Contour::Flat) || t.duration.elapsed {
            return vec![(start, finish, a.units)];
        }
        let span = self.assignment_span(ai);
        let weights = a.contour.weights();
        let cut = |i: usize| (i as i128 * span as i128 / weights.len() as i128) as i64;
        let sum: f64 = weights
            .iter()
            .enumerate()
            .map(|(i, &w)| (cut(i + 1) - cut(i)) as f64 * w as f64)
            .sum();
        if sum <= 0. {
            return vec![];
        }
        let mut result = vec![];
        for (lo, hi, delay) in t.segments(span) {
            for (i, &weight) in weights.iter().enumerate() {
                let (a0, b0) = (lo.max(cut(i)), hi.min(cut(i + 1)));
                if a0 >= b0 {
                    continue;
                }
                let s = cal.next_working_start(cal.add_work(start, a0.saturating_add(delay)));
                let f = cal.add_work(start, b0.saturating_add(delay)).min(finish);
                if s < f {
                    result.push((s, f, a.units * span as f64 * weight as f64 / sum));
                }
            }
        }
        result
    }
}

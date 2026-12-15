//! Project data model. Field names and semantics follow Microsoft Project
//! (and its MSPDI XML schema) so the concepts map one-to-one.

use crate::calendar::Calendar;
use crate::duration::{DurUnit, Duration, DurationSettings, Lag};
use chrono::{Datelike, NaiveDate, NaiveDateTime, NaiveTime, Timelike};
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum LinkType {
    FS,
    SS,
    FF,
    SF,
}

impl LinkType {
    pub const ALL: [LinkType; 4] = [LinkType::FS, LinkType::SS, LinkType::FF, LinkType::SF];
    pub fn code(&self) -> &'static str {
        match self {
            LinkType::FS => "FS",
            LinkType::SS => "SS",
            LinkType::FF => "FF",
            LinkType::SF => "SF",
        }
    }
    pub fn long_name(&self) -> &'static str {
        match self {
            LinkType::FS => "Finish-to-Start (FS)",
            LinkType::SS => "Start-to-Start (SS)",
            LinkType::FF => "Finish-to-Finish (FF)",
            LinkType::SF => "Start-to-Finish (SF)",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Link {
    /// Unique ID of the predecessor task.
    pub pred: u32,
    pub kind: LinkType,
    pub lag: Lag,
}

/// A task waiting on a board item (a story, task, bug or a whole epic):
/// finish-to-start, with an optional lag. Until the item is done the task
/// follows the finish of the sprint it's planned in; once it's done, the
/// day it was finished.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct BoardDep {
    pub ticket: u32,
    #[serde(default)]
    pub lag: Lag,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum ConstraintType {
    ASAP,
    ALAP,
    MSO,
    MFO,
    SNET,
    SNLT,
    FNET,
    FNLT,
}

impl ConstraintType {
    pub const ALL: [ConstraintType; 8] = [
        ConstraintType::ASAP,
        ConstraintType::ALAP,
        ConstraintType::MSO,
        ConstraintType::MFO,
        ConstraintType::SNET,
        ConstraintType::SNLT,
        ConstraintType::FNET,
        ConstraintType::FNLT,
    ];
    pub fn label(&self) -> &'static str {
        match self {
            ConstraintType::ASAP => "As Soon As Possible",
            ConstraintType::ALAP => "As Late As Possible",
            ConstraintType::MSO => "Must Start On",
            ConstraintType::MFO => "Must Finish On",
            ConstraintType::SNET => "Start No Earlier Than",
            ConstraintType::SNLT => "Start No Later Than",
            ConstraintType::FNET => "Finish No Earlier Than",
            ConstraintType::FNLT => "Finish No Later Than",
        }
    }
    pub fn needs_date(&self) -> bool {
        !matches!(self, ConstraintType::ASAP | ConstraintType::ALAP)
    }
    /// Flexible constraints don't tie a task to a date (shown without the
    /// red-dot indicator in Project).
    pub fn is_inflexible(&self) -> bool {
        matches!(self, ConstraintType::MSO | ConstraintType::MFO)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum TaskMode {
    Auto,
    Manual,
}

/// Values computed by the scheduler; never persisted.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Computed {
    pub start: Option<NaiveDateTime>,
    pub finish: Option<NaiveDateTime>,
    pub early_start: Option<NaiveDateTime>,
    pub early_finish: Option<NaiveDateTime>,
    pub late_start: Option<NaiveDateTime>,
    pub late_finish: Option<NaiveDateTime>,
    /// Working minutes.
    pub total_slack: i64,
    pub free_slack: i64,
    pub critical: bool,
    pub is_summary: bool,
    /// For summaries: rolled-up working duration.
    pub summary_duration: i64,
    /// Rolled-up percent complete for summaries.
    pub percent_complete: f64,
    pub outline_number: String,
    /// Scheduling conflict message, if any (shown as an indicator).
    pub conflict: Option<String>,
    pub deadline_missed: bool,
    /// What determined the task's start (Task Inspector).
    pub start_driver: StartDriver,
    /// Links that drive the start: (predecessor task uid as linked, link type).
    pub driving_links: Vec<(u32, LinkType)>,
    /// Leaf tasks whose dates drive this task's start (for Task Path).
    pub driving_preds: Vec<u32>,
    pub start_slack: i64,
    pub finish_slack: i64,
    pub status: TaskStatus,
    /// Behind schedule at the status date (Late Tasks bar style).
    pub late: bool,
    /// Total work of the task's assignments (working minutes); rolled up
    /// for summaries.
    pub work: i64,
    /// Fixed cost + assignment costs; rolled up for summaries.
    pub cost: f64,
    /// The parts of `cost` accruing at the start and at the finish.
    pub cost_at_start: f64,
    pub cost_at_end: f64,
    /// One of the task's resources is overallocated while it works on it.
    pub overallocated: bool,
    /// Where the task would start without its leveling delay (the early
    /// start the delay is measured from).
    pub unleveled_start: Option<NaiveDateTime>,
    /// Tracking (working minutes / money), rolled up for summaries.
    pub actual_work: i64,
    pub actual_cost: f64,
    /// Earned value at the status date: planned value (BCWS), earned
    /// value (BCWP), actual cost (ACWP); and the baseline cost (BAC).
    pub bcws: f64,
    pub bcwp: f64,
    pub acwp: f64,
    pub bac: f64,
    /// Board items it waits on that aren't done yet (ticket ids).
    pub board_waiting: Vec<u32>,
    /// Problems with its board dependencies (unplanned story, loop).
    pub board_notes: Vec<String>,
    /// Board items whose sprint drives its start (ticket ids).
    pub board_driving: Vec<u32>,
}

/// Why a task starts when it does — the Task Inspector's "factors".
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum StartDriver {
    #[default]
    ProjectStart,
    Predecessors,
    Constraint,
    ParentConstraint,
    /// Delayed by resource leveling (Leveling Delay).
    Leveling,
    /// Started: the actual start is a fact, not a calculation.
    Actual,
    /// A finished board item it waits on (the day it was done).
    BoardItem,
    ManualDates,
    AsLateAsPossible,
    Circular,
}

/// Project's Status field.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum TaskStatus {
    #[default]
    FutureTask,
    OnSchedule,
    Late,
    Complete,
}

impl TaskStatus {
    pub fn label(&self) -> &'static str {
        match self {
            TaskStatus::FutureTask => "Future Task",
            TaskStatus::OnSchedule => "On Schedule",
            TaskStatus::Late => "Late",
            TaskStatus::Complete => "Complete",
        }
    }
}

/// A saved baseline of a task (Project ▸ Set Baseline; Baseline 0–10).
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Baseline {
    /// Summary overhead, separate from child costs. Older snapshots and XML omit it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub summary_fixed_cost: Option<f64>,
    pub start: NaiveDateTime,
    pub finish: NaiveDateTime,
    /// Working minutes.
    pub duration: i64,
    /// Work (working minutes) and cost at the time (0.5 files: 0).
    #[serde(default)]
    pub work: i64,
    #[serde(default)]
    pub cost: f64,
    /// The parts of `cost` that accrue at the start and at the finish (the
    /// rest is prorated): when the cost was planned to be spent.
    #[serde(default)]
    pub cost_at_start: f64,
    #[serde(default)]
    pub cost_at_end: f64,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Task {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub estimate: Option<crate::simulation::Estimate>,
    #[serde(default)]
    pub pauses: Vec<crate::work::Pause>,
    #[serde(default,skip_serializing_if="std::collections::BTreeMap::is_empty")]
    pub baseline_pauses: std::collections::BTreeMap<usize,Vec<crate::work::Pause>>,
    pub uid: u32,
    pub name: String,
    pub outline_level: u32,
    pub mode: TaskMode,
    pub duration: Duration,
    /// For manually scheduled tasks: the user-entered start (finish is
    /// derived from duration). Also remembered for auto tasks so switching
    /// modes is lossless.
    pub manual_start: Option<NaiveDateTime>,
    pub constraint: ConstraintType,
    pub constraint_date: Option<NaiveDateTime>,
    pub deadline: Option<NaiveDateTime>,
    /// Explicit "Mark task as milestone" flag (zero-duration tasks are
    /// milestones automatically).
    pub milestone: bool,
    pub percent_complete: f64,
    pub notes: String,
    pub predecessors: Vec<Link>,
    pub collapsed: bool,
    /// "Display on Timeline" (Task Information ▸ General).
    #[serde(default)]
    pub on_timeline: bool,
    /// Format ▸ Format Bar colour override for this task's bar.
    #[serde(default)]
    pub bar_color: Option<crate::format::Rgb>,
    #[serde(default)]
    pub baseline: Option<Baseline>,
    /// Fixed Units / Fixed Duration / Fixed Work (Task Information ▸ Advanced).
    #[serde(default)]
    pub task_type: TaskType,
    #[serde(default)]
    pub effort_driven: bool,
    #[serde(default)]
    pub fixed_cost: f64,
    /// 0–1000, default 500; higher-priority tasks are levelled first.
    #[serde(default = "default_priority")]
    pub priority: u32,
    /// Delay added by resource leveling, in working minutes.
    #[serde(default)]
    pub leveling_delay: i64,
    /// A sprint: holds Kanban tickets, and its % complete comes from them.
    #[serde(default)]
    pub is_sprint: bool,
    /// Board items (stories, epics) this task waits on.
    #[serde(default)]
    pub board_deps: Vec<BoardDep>,
    /// Project's Active field: an inactive task stays in the plan (struck
    /// through) but doesn't drive successors, roll up into summaries, or
    /// book its resources.
    #[serde(default = "yes")]
    pub active: bool,
    /// A recurring task's pattern (on the summary of its occurrences).
    #[serde(default)]
    pub recurrence: Option<crate::recurring::Recurrence>,
    /// % complete was last set by the board (a sprint's tickets or an
    /// epic); when that source goes away it's reset rather than left stale.
    #[serde(default)]
    pub board_driven: bool,
    /// Tracking: when work really started / finished.
    #[serde(default)]
    pub actual_start: Option<NaiveDateTime>,
    #[serde(default)]
    pub actual_finish: Option<NaiveDateTime>,
    /// Baselines 1–10 (Baseline 0 is `baseline`).
    #[serde(default)]
    pub baselines: [Option<Baseline>; 10],
    /// Task calendar (a base calendar's uid); `None`: the project calendar.
    #[serde(default)]
    pub calendar: Option<u32>,
    /// Scheduling ignores resource calendars (only the task calendar counts).
    #[serde(default)]
    pub ignore_resource_calendars: bool,
    /// Custom field values ("Text1" → value); unset fields aren't stored.
    #[serde(default)]
    pub custom: std::collections::BTreeMap<String, crate::custom_fields::CustomValue>,
    /// Physical % Complete: progress judged by the work done, not the time
    /// spent (used for earned value when `ev_method` says so).
    #[serde(default)]
    pub physical_percent: f64,
    /// Task Information ▸ Advanced ▸ Earned value method.
    #[serde(default)]
    pub ev_method: EvMethod,
    #[serde(skip)]
    pub calc: Computed,
}

/// How a task's earned value (BCWP) is measured: Project's two methods,
/// and the discrete earned value techniques of DoD EVMS.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum EvMethod {
    /// Baseline cost × % Complete.
    #[default]
    PercentComplete,
    /// Baseline cost × Physical % Complete.
    PhysicalPercentComplete,
    /// 0/100: nothing is earned (or planned) until the task finishes.
    ZeroHundred,
    /// 50/50: half is earned (and planned) at the start, half at the finish.
    FiftyFifty,
    /// Level of effort: earned with the passage of time (BCWP = BCWS), so
    /// it never shows a schedule variance.
    LevelOfEffort,
}

impl EvMethod {
    pub const ALL: [EvMethod; 5] = [EvMethod::PercentComplete, EvMethod::PhysicalPercentComplete, EvMethod::ZeroHundred, EvMethod::FiftyFifty, EvMethod::LevelOfEffort];
    pub fn label(self) -> &'static str {
        match self {
            EvMethod::PercentComplete => "% Complete",
            EvMethod::PhysicalPercentComplete => "Physical % Complete",
            EvMethod::ZeroHundred => "0/100",
            EvMethod::FiftyFifty => "50/50",
            EvMethod::LevelOfEffort => "Level of Effort",
        }
    }
    /// For typing into the Earned Value Method column.
    pub fn parse(s: &str) -> Option<EvMethod> {
        let k: String = s.trim().to_lowercase().chars().filter(|c| c.is_alphanumeric() || *c == '%' || *c == '/').collect();
        Some(match k.as_str() {
            "%complete" | "percentcomplete" | "%" | "pct" => EvMethod::PercentComplete,
            "physical%complete" | "physicalpercentcomplete" | "physical" => EvMethod::PhysicalPercentComplete,
            "0/100" | "0100" => EvMethod::ZeroHundred,
            "50/50" | "5050" => EvMethod::FiftyFifty,
            "levelofeffort" | "loe" => EvMethod::LevelOfEffort,
            _ => return None,
        })
    }
}

/// Earned value terms: the names PMI (PMBOK) and DoD EVMS (EIA-748,
/// IPMDAR) use for the same quantities, or both, as Project shows them.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum EvTerms {
    /// PV, EV, AC.
    #[default]
    Pmi,
    /// BCWS, BCWP, ACWP.
    Dod,
    /// PV (BCWS), EV (BCWP), AC (ACWP).
    Both,
}

impl EvTerms {
    pub const ALL: [EvTerms; 3] = [EvTerms::Pmi, EvTerms::Dod, EvTerms::Both];
    pub fn label(self) -> &'static str {
        match self {
            EvTerms::Pmi => "PMI (PV, EV, AC)",
            EvTerms::Dod => "DoD EVMS (BCWS, BCWP, ACWP)",
            EvTerms::Both => "Both (PV (BCWS), …)",
        }
    }
}

/// How the estimate at completion is forecast.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum EacMethod {
    /// EAC = AC + (BAC − EV) ÷ CPI: the rest costs what the work so far
    /// did (Project's EAC field, and the usual one).
    #[default]
    Cpi,
    /// EAC = AC + (BAC − EV) ÷ (CPI × SPI): cost and schedule performance
    /// both carry on (the composite index).
    CpiSpi,
    /// EAC = AC + (BAC − EV): the rest goes to budget (the overrun so far
    /// was a one-off).
    BudgetRate,
    /// EAC = the scheduled cost: actual cost plus what the plan says the
    /// rest costs now (a bottom-up estimate).
    Schedule,
}

impl EacMethod {
    pub const ALL: [EacMethod; 4] = [EacMethod::Cpi, EacMethod::CpiSpi, EacMethod::BudgetRate, EacMethod::Schedule];
    pub fn label(self) -> &'static str {
        match self {
            EacMethod::Cpi => "AC + (BAC − EV) ÷ CPI (Project's)",
            EacMethod::CpiSpi => "AC + (BAC − EV) ÷ (CPI × SPI)",
            EacMethod::BudgetRate => "AC + (BAC − EV)",
            EacMethod::Schedule => "Scheduled cost (bottom-up)",
        }
    }
}

fn default_priority() -> u32 {
    500
}

fn yes() -> bool {
    true
}

/// Which of Work = Duration × Units stays fixed when one of them changes.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum TaskType {
    #[default]
    FixedUnits,
    FixedDuration,
    FixedWork,
}

impl TaskType {
    pub const ALL: [TaskType; 3] = [TaskType::FixedUnits, TaskType::FixedDuration, TaskType::FixedWork];
    pub fn label(&self) -> &'static str {
        match self {
            TaskType::FixedUnits => "Fixed Units",
            TaskType::FixedDuration => "Fixed Duration",
            TaskType::FixedWork => "Fixed Work",
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum ResourceType {
    #[default]
    Work,
    Material,
    Cost,
}

impl ResourceType {
    pub const ALL: [ResourceType; 3] = [ResourceType::Work, ResourceType::Material, ResourceType::Cost];
    pub fn label(&self) -> &'static str {
        match self {
            ResourceType::Work => "Work",
            ResourceType::Material => "Material",
            ResourceType::Cost => "Cost",
        }
    }
}

/// When a resource's cost is incurred (Resource Sheet ▸ Accrue At).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Accrue {
    Start,
    #[default]
    Prorated,
    End,
}

impl Accrue {
    pub const ALL: [Accrue; 3] = [Accrue::Start, Accrue::Prorated, Accrue::End];
    pub fn label(&self) -> &'static str {
        match self {
            Accrue::Start => "Start",
            Accrue::Prorated => "Prorated",
            Accrue::End => "End",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Resource {
    pub uid: u32,
    pub name: String,
    pub rtype: ResourceType,
    /// Unit of measure for material resources ("tons", "licences").
    pub material_label: String,
    pub initials: String,
    pub group: String,
    /// E-mail address (Jira assignees match on it too).
    pub email: String,
    /// 1.0 = 100% (one full-time person).
    pub max_units: f64,
    /// Per hour for work resources, per unit for material resources.
    pub std_rate: f64,
    pub ovt_rate: f64,
    pub cost_per_use: f64,
    pub accrue: Accrue,
    /// The resource's own calendar = project calendar + these changes.
    /// An imported calendar can be independent of the project holidays.
    pub independent_calendar: bool,
    pub exceptions: Vec<crate::calendar::CalendarException>,
    pub week: Option<[Vec<crate::calendar::Shift>; 7]>,
    pub notes: String,
}

impl Default for Resource {
    fn default() -> Self {
        Resource {
            uid: 0,
            name: String::new(),
            rtype: ResourceType::Work,
            material_label: String::new(),
            initials: String::new(),
            group: String::new(),
            email: String::new(),
            max_units: 1.0,
            std_rate: 0.0,
            ovt_rate: 0.0,
            cost_per_use: 0.0,
            accrue: Accrue::Prorated,
            independent_calendar: false,
            exceptions: vec![],
            week: None,
            notes: String::new(),
        }
    }
}

/// A resource working on a task.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Assignment {
    #[serde(default)]
    pub overtime: i64,
    #[serde(default)]
    pub contour: crate::work::Contour,
    pub task: u32,
    pub resource: u32,
    /// Work resources: 1.0 = 100%. Material resources: quantity.
    pub units: f64,
    /// Work resources: working minutes.
    pub work: i64,
    /// Cost resources: the amount assigned.
    #[serde(default)]
    pub cost: f64,
}

/// Values computed per assignment by the scheduler.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct AssignmentCalc {
    pub start: Option<NaiveDateTime>,
    pub finish: Option<NaiveDateTime>,
    pub cost: f64,
    pub overallocated: bool,
}

/// Values computed per resource by the scheduler.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ResourceCalc {
    pub work: i64,
    pub cost: f64,
    pub overallocated: bool,
    /// Periods where assigned units exceed Max Units.
    pub over_intervals: Vec<(NaiveDateTime, NaiveDateTime)>,
    /// Highest total units assigned at any moment.
    pub peak_units: f64,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum LevelingOrder {
    IdOnly,
    #[default]
    Standard,
    PriorityStandard,
}

impl LevelingOrder {
    pub const ALL: [LevelingOrder; 3] = [LevelingOrder::IdOnly, LevelingOrder::Standard, LevelingOrder::PriorityStandard];
    pub fn label(&self) -> &'static str {
        match self {
            LevelingOrder::IdOnly => "ID Only",
            LevelingOrder::Standard => "Standard",
            LevelingOrder::PriorityStandard => "Priority, Standard",
        }
    }
}

impl Task {
    pub fn new(uid: u32, name: impl Into<String>, mode: TaskMode, settings: &DurationSettings) -> Self {
        let mut d = Duration::days(1.0, settings);
        d.estimated = true;
        Task {
            estimate: Default::default(),
            pauses: vec![],
            baseline_pauses: Default::default(),
            uid,
            name: name.into(),
            outline_level: 1,
            mode,
            duration: d,
            manual_start: None,
            constraint: ConstraintType::ASAP,
            constraint_date: None,
            deadline: None,
            milestone: false,
            percent_complete: 0.0,
            notes: String::new(),
            predecessors: vec![],
            collapsed: false,
            on_timeline: false,
            bar_color: None,
            baseline: None,
            task_type: TaskType::FixedUnits,
            effort_driven: false,
            fixed_cost: 0.0,
            priority: 500,
            leveling_delay: 0,
            is_sprint: false,
            board_driven: false,
            board_deps: vec![],
            recurrence: None,
            active: true,
            actual_start: None,
            actual_finish: None,
            baselines: [None; 10],
            calendar: None,
            ignore_resource_calendars: false,
            custom: Default::default(),
            physical_percent: 0.0,
            ev_method: EvMethod::PercentComplete,
            calc: Computed::default(),
        }
    }

    /// Baseline `n` (0 = Baseline, 1–10 = Baseline 1…10).
    pub fn baseline_slot(&self, n: usize) -> Option<Baseline> {
        match n {
            0 => self.baseline,
            1..=10 => self.baselines[n - 1],
            _ => None,
        }
    }

    pub fn baseline_slot_mut(&mut self, n: usize) -> &mut Option<Baseline> {
        match n {
            0 => &mut self.baseline,
            _ => &mut self.baselines[(n.clamp(1, 10)) - 1],
        }
    }

    pub fn is_milestone(&self) -> bool {
        !self.calc.is_summary && (self.milestone || self.duration.is_zero())
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    pub durations: DurationSettings,
    pub default_start_minute: u32,
    pub default_finish_minute: u32,
    /// "New tasks created: Auto Scheduled" (status-bar toggle in Project).
    pub new_tasks_auto: bool,
    /// "Tasks will always honor their constraint dates".
    pub honor_constraints: bool,
    /// "Tasks are critical if slack is less than or equal to" (minutes).
    pub critical_slack_threshold: i64,
    pub default_duration_unit: DurUnit,
    /// "Calculate multiple critical paths": every chain end is critical
    /// relative to its own finish, not the project finish.
    pub multiple_critical_paths: bool,
    pub default_task_type: TaskType,
    pub new_tasks_effort_driven: bool,
    /// Typing an unknown name in Resource Names creates the resource.
    pub auto_add_resources: bool,
    pub currency_symbol: String,
    pub currency_digits: u8,
    pub currency_after: bool,
    pub group_digits: bool,
    pub number_digits: u8,
    pub leveling_order: LevelingOrder,
    pub level_within_slack: bool,
    /// Options ▸ Advanced ▸ Default task earned value method.
    pub default_ev_method: EvMethod,
    /// Options ▸ Advanced ▸ Baseline for earned value calculations
    /// (0 = Baseline, 1–10 = Baseline 1…10).
    pub ev_baseline: u8,
    /// The names earned value goes by: PMI, DoD, or both.
    pub ev_terms: EvTerms,
    /// How EAC is forecast.
    pub eac_method: EacMethod,
}

impl Default for Settings {
    fn default() -> Self {
        Settings {
            durations: DurationSettings::default(),
            default_start_minute: 8 * 60,
            default_finish_minute: 17 * 60,
            new_tasks_auto: true,
            honor_constraints: true,
            critical_slack_threshold: 0,
            default_duration_unit: DurUnit::Day,
            multiple_critical_paths: false,
            default_task_type: TaskType::FixedUnits,
            new_tasks_effort_driven: false,
            auto_add_resources: true,
            currency_symbol: "$".into(),
            currency_digits: 2, currency_after:false, group_digits:true, number_digits:2,
            leveling_order: LevelingOrder::Standard,
            level_within_slack: false,
            default_ev_method: EvMethod::PercentComplete,
            ev_baseline: 0,
            ev_terms: EvTerms::Pmi,
            eac_method: EacMethod::Cpi,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Project {
    /// Stable namespace for task events across saves, renames and rescheduling.
    #[serde(default)]
    pub calendar_id: u64,
    #[serde(default, skip_serializing_if = "crate::scenarios::Planning::is_empty")]
    pub planning: crate::scenarios::Planning,
    pub title: String,
    pub manager: String,
    pub start: NaiveDateTime,
    pub status_date: Option<NaiveDateTime>,
    pub calendar: Calendar,
    pub settings: Settings,
    pub tasks: Vec<Task>,
    pub next_uid: u32,
    /// Gantt view formatting (bar styles, gridlines, layout, timescale).
    #[serde(default)]
    pub format: crate::format::GanttFormat,
    #[serde(default)]
    pub resources: Vec<Resource>,
    #[serde(default)]
    pub assignments: Vec<Assignment>,
    #[serde(default = "one")]
    pub next_res_uid: u32,
    /// Kanban tickets (stories), in board order.
    #[serde(default)]
    pub tickets: Vec<crate::board::Ticket>,
    #[serde(default = "one")]
    pub next_ticket_id: u32,
    #[serde(default)]
    pub board: crate::board::BoardSettings,
    /// When each baseline (0–10) was last saved.
    #[serde(default)]
    pub baseline_saved: [Option<NaiveDateTime>; 11],
    /// Custom filters (View ▸ Filter ▸ New Filter…).
    #[serde(default)]
    pub views: crate::views::Views,
    /// Base calendars besides the project calendar, for tasks (Night Shift,
    /// 24 Hours, your own).
    #[serde(default)]
    pub calendars: Vec<BaseCalendar>,
    /// Custom field renames (Project ▸ Custom Fields): "Text1" → "Team".
    #[serde(default)]
    pub custom_aliases: std::collections::BTreeMap<String, String>,
    /// Project Information ▸ Schedule from: Project Finish Date. When set,
    /// the plan is scheduled back from this date and `start` is computed
    /// (the earliest late start).
    #[serde(default)]
    pub finish_date: Option<NaiveDateTime>,
    /// The risk register (risks, opportunities, issues).
    #[serde(default)]
    pub risks: Vec<crate::risks::Risk>,
    #[serde(default)]
    pub risk_settings: crate::risks::RiskSettings,
    /// The system diagram (experimental): elements, interfaces, and the work
    /// tied to them.
    #[serde(default)]
    pub system: crate::system::SystemModel,
    #[serde(skip)]
    pub calc: ProjectCalc,
}

fn one() -> u32 {
    1
}

/// A base calendar a task can use (Task Information ▸ Advanced ▸ Calendar).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct BaseCalendar {
    pub uid: u32,
    pub calendar: Calendar,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct ProjectCalc {
    pub finish: Option<NaiveDateTime>,
    pub errors: Vec<String>,
    /// Parallel to `Project::assignments`.
    pub assignments: Vec<AssignmentCalc>,
    /// Parallel to `Project::resources`.
    pub resources: Vec<ResourceCalc>,
    /// Effective calendar per resource (project calendar + its changes),
    /// then the project calendar, base calendars, and resource ∩ task
    /// calendar intersections (see `Project::build_calendar_index`).
    pub resource_calendars: Vec<crate::calendar::Calendar>,
    /// Parallel to `Project::assignments`: index into `resource_calendars`
    /// of the calendar the assignment works on.
    pub assignment_cal: Vec<usize>,
    /// Parallel to `Project::tasks`: index of the calendar the task's
    /// duration is measured on.
    pub task_cal: Vec<usize>,
    pub total_cost: f64,
    pub total_work: i64,
}

impl Project {
    pub(crate) fn fresh_calendar_id() -> u64 {
        use std::hash::BuildHasher;
        use std::sync::atomic::{AtomicUsize, Ordering};
        static NEXT: AtomicUsize = AtomicUsize::new(0);
        std::collections::hash_map::RandomState::new()
            .hash_one((chrono::Utc::now().timestamp_nanos_opt(), NEXT.fetch_add(1, Ordering::Relaxed)))
            .max(1)
    }

    pub fn new(start_date: NaiveDate) -> Self {
        let settings = Settings::default();
        let start = start_date.and_time(minute_time(settings.default_start_minute));
        Project {
            calendar_id: Self::fresh_calendar_id(),
            title: "Project1".into(),
            manager: String::new(),
            start,
            status_date: None,
            calendar: Calendar::standard(),
            settings,
            tasks: vec![],
            next_uid: 1,
            format: Default::default(),
            resources: vec![],
            assignments: vec![],
            next_res_uid: 1,
            tickets: vec![],
            next_ticket_id: 1,
            board: Default::default(),
            baseline_saved: [None; 11],
            views: Default::default(),
            calendars: vec![],
            custom_aliases: Default::default(),
            finish_date: None,
            risks: vec![],
            planning: Default::default(),
            risk_settings: Default::default(),
            system: Default::default(),
            calc: ProjectCalc::default(),
        }
    }

    pub fn alloc_uid(&mut self) -> u32 {
        let u = self.next_uid;
        if u != u32::MAX && u != 0 {
            self.next_uid += 1;
            return u;
        }
        // out of IDs at the top (a file used the last one): the lowest one
        // not in use
        let used: std::collections::HashSet<u32> = self.tasks.iter().map(|t| t.uid).collect();
        (1..u32::MAX).find(|x| !used.contains(x)).unwrap_or(u32::MAX)
    }

    pub fn index_of_uid(&self, uid: u32) -> Option<usize> {
        self.tasks.iter().position(|t| t.uid == uid)
    }

    pub fn task_by_uid(&self, uid: u32) -> Option<&Task> {
        self.tasks.iter().find(|t| t.uid == uid)
    }

    /// Row ID (1-based) as shown in the ID column.
    pub fn id_of_uid(&self, uid: u32) -> Option<usize> {
        self.index_of_uid(uid).map(|i| i + 1)
    }

    /// Rows that are inactive themselves or under an inactive summary.
    pub fn inactive_mask(&self) -> Vec<bool> {
        let mut out = vec![false; self.tasks.len()];
        let mut stack: Vec<(u32, bool)> = vec![];
        for (i, t) in self.tasks.iter().enumerate() {
            while stack.last().is_some_and(|&(l, _)| l >= t.outline_level) {
                stack.pop();
            }
            let inherited = stack.last().is_some_and(|&(_, x)| x);
            out[i] = inherited || !t.active;
            stack.push((t.outline_level, out[i]));
        }
        out
    }

    pub fn is_summary(&self, idx: usize) -> bool {
        idx + 1 < self.tasks.len() && self.tasks[idx + 1].outline_level > self.tasks[idx].outline_level
    }

    /// Exclusive end index of the subtree rooted at `idx`.
    pub fn subtree_end(&self, idx: usize) -> usize {
        let lvl = self.tasks[idx].outline_level;
        let mut j = idx + 1;
        while j < self.tasks.len() && self.tasks[j].outline_level > lvl {
            j += 1;
        }
        j
    }

    pub fn parent_of(&self, idx: usize) -> Option<usize> {
        let lvl = self.tasks[idx].outline_level;
        // a top-level task has no parent: don't scan back to row 0 for one
        if lvl <= 1 {
            return None;
        }
        (0..idx).rev().find(|&j| self.tasks[j].outline_level < lvl)
    }

    pub fn ancestors_of(&self, idx: usize) -> Vec<usize> {
        let mut out = vec![];
        let mut cur = idx;
        while let Some(p) = self.parent_of(cur) {
            out.push(p);
            cur = p;
        }
        out
    }

    /// True if row `idx` is hidden because an ancestor is collapsed.
    pub fn is_hidden(&self, idx: usize) -> bool {
        self.ancestors_of(idx).iter().any(|&a| self.tasks[a].collapsed)
    }

    /// Visible row indices in display order.
    pub fn visible_rows(&self) -> Vec<usize> {
        let mut out = vec![];
        let mut i = 0;
        while i < self.tasks.len() {
            out.push(i);
            if self.tasks[i].collapsed && self.is_summary(i) {
                i = self.subtree_end(i);
            } else {
                i += 1;
            }
        }
        out
    }

    /// Ensure outline levels form a valid tree: first task level 1, and no
    /// task more than one level deeper than its predecessor row.
    pub fn normalize_outline(&mut self) {
        let mut prev = 0u32;
        for t in self.tasks.iter_mut() {
            if t.outline_level < 1 {
                t.outline_level = 1;
            }
            if t.outline_level > prev + 1 {
                t.outline_level = prev + 1;
            }
            prev = t.outline_level;
        }
    }

    pub fn default_start_time(&self) -> NaiveTime {
        minute_time(self.settings.default_start_minute)
    }
    pub fn default_finish_time(&self) -> NaiveTime {
        minute_time(self.settings.default_finish_minute)
    }

    /// Parse a duration using this project's settings.
    pub fn parse_duration(&self, text: &str) -> Result<Duration, String> {
        Duration::parse(text, &self.settings.durations, self.settings.default_duration_unit)
    }

    pub fn format_duration_minutes(&self, minutes: i64, unit: DurUnit) -> String {
        Duration::from_minutes(minutes, unit).format(&self.settings.durations)
    }
}

pub fn minute_time(m: u32) -> NaiveTime {
    NaiveTime::from_hms_opt((m / 60).min(23), m % 60, 0).unwrap()
}

/// Format like Project's default date format: "Mon 1/5/26".
pub fn fmt_date(dt: NaiveDateTime) -> String {
    format!(
        "{} {}/{}/{:02}",
        dt.format("%a"),
        dt.month(),
        dt.day(),
        dt.year() % 100
    )
}

/// Long form with time: "Mon 1/5/26 8:00 AM".
pub fn fmt_datetime(dt: NaiveDateTime) -> String {
    let h = dt.hour();
    let (h12, ampm) = match h {
        0 => (12, "AM"),
        1..=11 => (h, "AM"),
        12 => (12, "PM"),
        _ => (h - 12, "PM"),
    };
    format!("{} {}:{:02} {}", fmt_date(dt), h12, dt.minute(), ampm)
}

/// Parse a date as typed into a Start/Finish/constraint cell. Accepts
/// "1/5/26", "1/5/2026", "Mon 1/5/26", "2026-01-05", each optionally
/// followed by a time ("8:00 AM", "17:00"). When no time is given,
/// `default_time` is used (Project uses 8 AM for starts, 5 PM for finishes).
pub fn parse_date(text: &str, default_time: NaiveTime) -> Result<NaiveDateTime, String> {
    let err = || format!("\"{}\" is not a valid date", text.trim());
    let mut t = text.trim().to_string();
    if t.is_empty() {
        return Err(err());
    }
    // strip a leading weekday name
    if let Some((first, rest)) = t.split_once(' ') {
        if first.chars().all(|c| c.is_ascii_alphabetic()) && first.len() >= 2 {
            t = rest.trim().to_string();
        }
    }
    let (date_part, time_part) = match t.split_once(' ') {
        Some((d, r)) => (d.to_string(), Some(r.trim().to_string())),
        None => (t.clone(), None),
    };
    let date = parse_date_only(&date_part).ok_or_else(err)?;
    if date < crate::calendar::min_date() || date > crate::calendar::max_date() {
        return Err(format!("\"{}\": dates must be between 1/1/1900 and 12/31/2200.", text.trim()));
    }
    let time = match time_part {
        None => default_time,
        Some(tp) => parse_time(&tp).ok_or_else(err)?,
    };
    Ok(date.and_time(time))
}

fn parse_date_only(s: &str) -> Option<NaiveDate> {
    if let Ok(d) = NaiveDate::parse_from_str(s, "%Y-%m-%d") {
        return Some(d);
    }
    let parts: Vec<&str> = s.split(['/', '-', '.']).collect();
    if parts.len() == 3 {
        let m: u32 = parts[0].parse().ok()?;
        let d: u32 = parts[1].parse().ok()?;
        let mut y: i32 = parts[2].parse().ok()?;
        if parts[2].len() <= 2 {
            y += if y < 70 { 2000 } else { 1900 };
        }
        return NaiveDate::from_ymd_opt(y, m, d);
    }
    if parts.len() == 2 {
        // "1/5" → current-ish year is ambiguous; use 2000+ rule with today's year
        let m: u32 = parts[0].parse().ok()?;
        let d: u32 = parts[1].parse().ok()?;
        let y = chrono::Local::now().year();
        return NaiveDate::from_ymd_opt(y, m, d);
    }
    None
}

pub fn parse_time(s: &str) -> Option<NaiveTime> {
    let u = s.trim().to_ascii_uppercase().replace('.', "");
    let (body, ampm) = if let Some(b) = u.strip_suffix("AM") {
        (b.trim().to_string(), Some(false))
    } else if let Some(b) = u.strip_suffix("PM") {
        (b.trim().to_string(), Some(true))
    } else {
        (u.clone(), None)
    };
    let (h, m) = match body.split_once(':') {
        Some((h, m)) => (h.parse::<u32>().ok()?, m.parse::<u32>().ok()?),
        None => (body.parse::<u32>().ok()?, 0),
    };
    let h = match ampm {
        Some(false) => {
            if h == 12 {
                0
            } else {
                h
            }
        }
        Some(true) => {
            if h == 12 {
                12
            } else {
                h + 12
            }
        }
        None => h,
    };
    NaiveTime::from_hms_opt(h, m, 0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn date_formats() {
        let d = NaiveDate::from_ymd_opt(2026, 1, 5).unwrap().and_hms_opt(8, 0, 0).unwrap();
        assert_eq!(fmt_date(d), "Mon 1/5/26");
        assert_eq!(fmt_datetime(d), "Mon 1/5/26 8:00 AM");
        let d = NaiveDate::from_ymd_opt(2026, 12, 25).unwrap().and_hms_opt(17, 0, 0).unwrap();
        assert_eq!(fmt_datetime(d), "Fri 12/25/26 5:00 PM");
    }

    #[test]
    fn date_parsing() {
        let t8 = NaiveTime::from_hms_opt(8, 0, 0).unwrap();
        let want = NaiveDate::from_ymd_opt(2026, 1, 5).unwrap().and_time(t8);
        assert_eq!(parse_date("1/5/26", t8).unwrap(), want);
        assert_eq!(parse_date("Mon 1/5/26", t8).unwrap(), want);
        assert_eq!(parse_date("1/5/2026", t8).unwrap(), want);
        assert_eq!(parse_date("2026-01-05", t8).unwrap(), want);
        assert_eq!(
            parse_date("1/5/26 5:00 PM", t8).unwrap(),
            NaiveDate::from_ymd_opt(2026, 1, 5).unwrap().and_hms_opt(17, 0, 0).unwrap()
        );
        assert_eq!(
            parse_date("Mon 1/5/26 13:30", t8).unwrap(),
            NaiveDate::from_ymd_opt(2026, 1, 5).unwrap().and_hms_opt(13, 30, 0).unwrap()
        );
        assert!(parse_date("13/45/26", t8).is_err());
        assert!(parse_date("tomorrow", t8).is_err());
    }
}

//! Master plans embed project schedules. The master owns the resource pool,
//! so cross-project links and leveling use the normal scheduling engine.
use crate::model::{ConstraintType, Project};
use std::collections::HashMap;
use std::fmt::Write;

impl Project {
    /// Match by name across files, never by file-local numeric resource IDs.
    /// Explicit pool imports update existing rates and availability. Inserting
    /// a schedule instead keeps the master's settings on conflicts.
    pub fn share_resources(
        &mut self,
        source: &Project,
        update: bool,
    ) -> Result<HashMap<u32, u32>, String> {
        let mut pool = self.resources.clone();
        let mut names = std::collections::HashSet::new();
        for r in &pool {
            if !names.insert(r.name.trim().to_lowercase()) {
                return Err(format!(
                    "Duplicate name in this project's resource pool: {}",
                    r.name
                ));
            }
        }
        let mut map = HashMap::new();
        let mut next = self.next_res_uid;
        for r in &source.resources {
            if r.name.trim().is_empty() {
                return Err("Name all resources before sharing a pool.".into());
            }
            let key = r.name.trim().to_lowercase();
            let imported = || {
                let mut copy = r.clone();
                if r.rtype == crate::model::ResourceType::Work && source.calendar != self.calendar {
                    let effective = r.effective_calendar(&source.calendar);
                    copy.week = Some(effective.week);
                    copy.exceptions = effective.exceptions;
                    copy.independent_calendar = true;
                }
                copy
            };
            let id = if let Some(local) = pool
                .iter_mut()
                .find(|x| x.name.trim().to_lowercase() == key)
            {
                if local.rtype != r.rtype || local.material_label != r.material_label {
                    return Err(format!(
                        "{} has incompatible resource types or units. Rename one resource first.",
                        r.name
                    ));
                }
                let uid = local.uid;
                if update {
                    *local = imported();
                    local.uid = uid;
                }
                uid
            } else {
                while pool.iter().any(|x| x.uid == next) {
                    next = next.checked_add(1).ok_or("Resource IDs exhausted")?;
                }
                let mut copy = imported();
                copy.uid = next;
                pool.push(copy);
                next = next.checked_add(1).ok_or("Resource IDs exhausted")?;
                next - 1
            };
            if map.values().any(|v| *v == id) {
                return Err(format!("Duplicate resource name: {}", r.name));
            }
            map.insert(r.uid, id);
        }
        self.resources = pool;
        self.next_res_uid = next;
        Ok(map)
    }

    pub fn insert_project(&mut self, source: &Project) -> Result<usize, String> {
        if source.tasks.is_empty() {
            return Err("The selected project has no tasks.".into());
        }
        if source.tasks.iter().any(|t| t.outline_level >= 100) {
            return Err("Outline too deep to nest.".into());
        }
        let mut master = self.clone();
        let resources = master.share_resources(source, false)?;
        let root = master.append_task(&source.title);
        master.tasks[root].outline_level = 1;
        // Allocate against the growing plan, including after UID wraparound.
        let mut ids = HashMap::new();
        for t in &source.tasks {
            let mut copy = t.clone();
            copy.uid = master.alloc_uid();
            ids.insert(t.uid, copy.uid);
            master.tasks.push(copy);
        }
        let mut calendars = HashMap::new();
        for (old, cal) in std::iter::once((None, &source.calendar))
            .chain(source.calendars.iter().map(|c| (Some(c.uid), &c.calendar)))
        {
            if cal == &master.calendar {
                calendars.insert(old, None);
                continue;
            }
            let mut name = format!("{} — {}", source.title, cal.name);
            while master.calendar_by_name(&name).is_some() || name == master.calendar.name {
                name.push_str(" (copy)");
            }
            let id = master.add_base_calendar(&name, crate::calendars::Template::Standard)?;
            let mut copy = cal.clone();
            copy.name = name;
            master.update_base_calendar(id, copy)?;
            calendars.insert(old, Some(id));
        }
        for task in &mut master.tasks[root + 1..] {
            task.outline_level += 1;
            task.calendar = calendars.get(&task.calendar).copied().flatten();
            for link in &mut task.predecessors {
                link.pred = *ids
                    .get(&link.pred)
                    .ok_or("Unresolved predecessor in inserted plan")?;
            }
            if let Some(r) = &mut task.recurrence {
                r.occurrences = r
                    .occurrences
                    .iter()
                    .filter_map(|id| ids.get(id).copied())
                    .collect();
            }
            task.is_sprint = false;
            task.board_driven = false;
            task.board_deps.clear();
            if task.constraint == ConstraintType::ASAP
                && source.start > master.start
                && !task.calc.is_summary
            {
                task.constraint = ConstraintType::SNET;
                task.constraint_date = Some(source.start);
            }
        }
        for mut a in source.assignments.iter().copied() {
            a.task = *ids.get(&a.task).ok_or("Missing assignment task")?;
            a.resource = *resources
                .get(&a.resource)
                .ok_or("Missing assignment resource")?;
            master.assignments.push(a);
        }
        crate::schedule::check_links(&master)?;
        *self = master;
        Ok(root)
    }

    /// Compare related revisions by stable task UID, independent of row order.
    pub fn compare_project(&self, before: &Project) -> String {
        let mut report = format!(
            "{} → {}\nFinish {:?} → {:?}\nCost {:.2} → {:.2}\n",
            before.title,
            self.title,
            before.calc.finish,
            self.calc.finish,
            before.calc.total_cost,
            self.calc.total_cost
        );
        let old: HashMap<_, _> = before.tasks.iter().map(|t| (t.uid, t)).collect();
        let assignments = |p: &Project, id| {
            p.assignments
                .iter()
                .filter(|a| a.task == id)
                .map(|a| {
                    let name = p
                        .resource_index(a.resource)
                        .map(|i| p.resources[i].name.as_str())
                        .unwrap_or("?");
                    format!(
                        "{} ({:.1}%, {:.2} h, {} min OT, {})",
                        name,
                        a.units * 100.,
                        a.work as f64 / 60.,
                        a.overtime,
                        a.contour.label()
                    )
                })
                .collect::<Vec<_>>()
                .join(", ")
        };
        let mut changes = 0;
        for t in &self.tasks {
            let Some(b) = old.get(&t.uid) else {
                let _ = writeln!(report, "+ #{} {}", t.uid, t.name);
                changes += 1;
                continue;
            };
            let mut details = String::new();
            macro_rules! change {
                ($label:expr,$a:expr,$b:expr) => {{
                    let (x, y) = ($a, $b);
                    if x != y {
                        let _ = writeln!(details, "  {}: {:?} → {:?}", $label, x, y);
                    }
                }};
            }
            change!("Name", &b.name, &t.name);
            change!("Duration (min)", b.duration.minutes, t.duration.minutes);
            change!("Pauses", &b.pauses, &t.pauses);
            change!("Start", b.calc.start, t.calc.start);
            change!("Finish", b.calc.finish, t.calc.finish);
            change!("Predecessors", &b.predecessors, &t.predecessors);
            change!(
                "Constraint",
                (b.constraint, b.constraint_date),
                (t.constraint, t.constraint_date)
            );
            change!("Critical", b.calc.critical, t.calc.critical);
            change!("Cost", b.calc.cost, t.calc.cost);
            change!("Complete (%)", b.percent_complete, t.percent_complete);
            change!("Active", b.active, t.active);
            change!(
                "Resources",
                assignments(before, t.uid),
                assignments(self, t.uid)
            );
            if !details.is_empty() {
                changes += 1;
                let _ = writeln!(report, "~ #{} {}\n{}", t.uid, t.name, details);
            }
        }
        for b in &before.tasks {
            if self.index_of_uid(b.uid).is_none() {
                changes += 1;
                let _ = writeln!(report, "− #{} {}", b.uid, b.name);
            }
        }
        format!("{changes} task changes (by UID)\n{report}")
    }
}

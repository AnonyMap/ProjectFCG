//! A sample schedule that exercises most scheduling features.

use crate::board::{IssueType, LinkKind, Priority};
use crate::calendar::CalendarException;
use crate::duration::Lag;
use crate::model::{ConstraintType, LinkType, Project};
use crate::ops::Field;
use crate::schedule::schedule;
use chrono::NaiveDate;

pub fn software_release() -> Project {
    let d = |y, m, dd| NaiveDate::from_ymd_opt(y, m, dd).unwrap();
    let mut p = Project::new(d(2026, 11, 2));
    p.title = "Software Release 2.0".into();
    p.manager = "Project Manager".into();
    for (name, a, b) in [
        ("Thanksgiving", d(2026, 11, 26), d(2026, 11, 27)),
        ("Winter holiday", d(2026, 12, 24), d(2027, 1, 1)),
    ] {
        p.calendar.exceptions.push(CalendarException {
            name: name.into(),
            start: a,
            end: b,
            shifts: vec![],
        });
    }
    // (name, outline level, duration)
    let rows: &[(&str, u32, &str)] = &[
        ("Planning", 1, "1d"),                      // 1
        ("Define requirements", 2, "5d"),           // 2
        ("Architecture review", 2, "3d"),           // 3
        ("Planning complete", 2, "0d"),             // 4
        ("Development", 1, "1d"),                   // 5
        ("Backend API", 2, "10d"),                  // 6
        ("Frontend UI", 2, "12d"),                  // 7
        ("Database migration", 2, "4d"),            // 8
        ("Code complete", 2, "0d"),                 // 9
        ("Testing", 1, "1d"),                       // 10
        ("Integration testing", 2, "6d"),           // 11
        ("Performance testing", 2, "4d"),           // 12
        ("User acceptance testing", 2, "5d"),       // 13
        ("Release", 1, "1d"),                       // 14
        ("User documentation", 2, "6d"),            // 15
        ("Release candidate build", 2, "1d"),       // 16
        ("Production deployment", 2, "4h"),         // 17
        ("Release 2.0 shipped", 2, "0d"),           // 18
    ];
    for (name, lvl, dur) in rows {
        let i = p.append_task(name);
        p.tasks[i].outline_level = *lvl;
        p.set_field_text(i, Field::Duration, dur).ok();
    }
    p.normalize_outline();
    let lag = |s: &str, p: &Project| Lag::parse(s, &p.settings.durations).unwrap();
    let links: &[(usize, usize, LinkType, &str)] = &[
        (2, 3, LinkType::FS, ""),
        (3, 4, LinkType::FS, ""),
        (4, 5, LinkType::FS, ""), // milestone → Development phase
        (6, 7, LinkType::SS, "+3d"),
        (6, 8, LinkType::FS, ""),
        (7, 9, LinkType::FS, ""),
        (8, 9, LinkType::FS, ""),
        (9, 11, LinkType::FS, ""),
        (11, 12, LinkType::SS, "+2d"),
        (11, 13, LinkType::FS, ""),
        (7, 15, LinkType::FF, "+2d"),
        (12, 16, LinkType::FS, ""),
        (13, 16, LinkType::FS, ""),
        (16, 17, LinkType::FS, "+1d"),
        (17, 18, LinkType::FS, ""),
    ];
    for &(a, b, k, l) in links {
        let lg = lag(l, &p);
        p.add_link(a - 1, b - 1, k, lg).expect("sample link");
    }
    p.tasks[1].percent_complete = 100.0;
    p.tasks[2].percent_complete = 60.0;
    p.tasks[1].notes = "Signed off by product and engineering leads.".into();
    p.set_constraint(14, ConstraintType::ALAP, None).ok();
    p.tasks[12].deadline = Some(d(2027, 1, 15).and_hms_opt(17, 0, 0).unwrap());
    for i in [0, 4, 9, 13, 3, 8, 17] {
        p.tasks[i].on_timeline = true;
    }
    // ---- team ----
    use crate::model::ResourceType;
    let people: &[(&str, &str, &str, f64, f64)] = &[
        // name, initials, group, max units, $/hr
        ("Priya Shah", "PS", "Management", 1.0, 85.0),
        ("Marco Ruiz", "MR", "Engineering", 1.0, 75.0),
        ("Lena Park", "LP", "Engineering", 1.0, 72.0),
        ("Sam Okafor", "SO", "QA", 1.0, 60.0),
        ("Devi Rao", "DR", "Docs", 0.5, 55.0),
        ("Ops Team", "OPS", "Operations", 2.0, 90.0),
    ];
    for (name, ini, group, max, rate) in people {
        let i = p.add_resource(name, ResourceType::Work);
        let r = &mut p.resources[i];
        r.initials = ini.to_string();
        r.group = group.to_string();
        r.max_units = *max;
        r.std_rate = *rate;
        r.ovt_rate = rate * 1.5;
    }
    let dev = p.add_resource("Test devices", ResourceType::Material);
    p.resources[dev].material_label = "devices".into();
    p.resources[dev].std_rate = 120.0;
    p.add_resource("Cloud hosting", ResourceType::Cost);
    // Lena is on vacation the week of Thanksgiving
    let lena = p.resource_by_name("Lena Park").unwrap();
    p.resources[lena].exceptions.push(CalendarException {
        name: "Vacation".into(),
        start: d(2026, 11, 23),
        end: d(2026, 11, 25),
        shifts: vec![],
    });
    let assign: &[(usize, &str)] = &[
        (1, "Priya Shah"),
        (2, "Priya Shah[50%],Marco Ruiz"),
        (5, "Marco Ruiz"),
        (6, "Lena Park"),
        (7, "Marco Ruiz[50%]"),
        (10, "Sam Okafor"),
        (11, "Sam Okafor,Test devices[5 devices]"),
        (12, "Sam Okafor[50%],Priya Shah[25%]"),
        (14, "Devi Rao[50%]"),
        (15, "Ops Team"),
        (16, "Ops Team[200%],Cloud hosting[$1,200]"),
    ];
    for (row, names) in assign {
        p.set_field_text(*row, Field::ResourceNames, names).expect("sample assignment");
    }
    p.tasks[16].fixed_cost = 500.0;
    sample_risks(&mut p);
    sample_system(&mut p);
    // Routine estimate uncertainty, excluding discrete events in the register.
    for (row, low, high) in [(5, 80, 130), (6, 85, 125), (7, 75, 150), (10, 90, 160),
                             (11, 80, 175), (12, 90, 140), (15, 75, 125), (16, 75, 200)] {
        p.tasks[row].estimate = Some(crate::simulation::Estimate { low, high });
    }
    schedule(&mut p);
    crate::scenarios::seed(&mut p);
    p
}

/// The sample's system diagram (shown with the experimental System
/// Diagram turned on): what Release 2.0 is made of, how the parts connect,
/// the work and risks behind each, and what each must achieve.
fn sample_system(p: &mut Project) {
    use crate::system::{Element, ElementKind as K, ElementState as S, Flow, InterfaceKind as I, Measure, WorkLink};
    let task = |p: &Project, name: &str| WorkLink::Task(p.tasks.iter().find(|t| t.name == name).expect("sample task").uid);
    let risk = |p: &Project, title: &str| WorkLink::Risk(p.risks.iter().find(|r| r.title == title).expect("sample risk").id);
    let measure = |name: &str, unit: &str, current: f64, target: f64, threshold: f64| Measure {
        name: name.into(),
        unit: unit.into(),
        current: Some(current),
        target: Some(target),
        threshold: Some(threshold),
        lower_is_better: true,
    };
    let el = |kind, name: &str, state, pos: [f32; 2], size: [f32; 2], work: Vec<WorkLink>, measures: Vec<Measure>| Element { kind, name: name.into(), state, pos, size, work, measures, ..Default::default() };
    let web = el(K::Software, "Web app", S::Build, [40.0, 80.0], [200.0, 90.0], vec![task(p, "Frontend UI")], vec![measure("Page load", "s", 2.4, 2.0, 3.0)]);
    let api = el(
        K::Software,
        "API service",
        S::Build,
        [290.0, 80.0],
        [200.0, 90.0],
        vec![task(p, "Backend API"), task(p, "Performance testing"), risk(p, "Load test misses peak traffic")],
        vec![measure("p95 latency", "ms", 180.0, 200.0, 300.0)],
    );
    let db = el(K::Component, "Database", S::Design, [540.0, 80.0], [190.0, 90.0], vec![task(p, "Database migration"), risk(p, "Migration corrupts legacy records")], vec![]);
    let ship = el(
        K::Subsystem,
        "Release & docs",
        S::Concept,
        [40.0, 210.0],
        [450.0, 100.0],
        vec![task(p, "User documentation"), task(p, "Release candidate build"), task(p, "Production deployment")],
        vec![],
    );
    let users = el(K::External, "Customers", S::Fielded, [40.0, 400.0], [200.0, 70.0], vec![], vec![]);
    let pay = el(K::External, "Payment provider", S::Fielded, [295.0, -150.0], [190.0, 70.0], vec![], vec![]);
    let s = &mut p.system;
    let sys = s.add_element(Element { kind: K::System, name: "Release 2.0".into(), state: S::Build, pos: [0.0, 0.0], size: [760.0, 340.0], ..Default::default() });
    let _ = sys;
    let [web, api, db, _ship, users, pay] = [web, api, db, ship, users, pay].map(|e| s.add_element(e));
    for (a, b, kind, label, flow) in [
        (users, web, I::Human, "Uses", Flow::Forward),
        (web, api, I::Data, "REST / JSON", Flow::Both),
        (api, db, I::Data, "SQL", Flow::Forward),
        (api, pay, I::Data, "Payments", Flow::Both),
    ] {
        if let Ok(id) = s.connect(a, b, kind) {
            if let Some(f) = s.interface_mut(id) {
                f.label = label.into();
                f.flow = flow;
            }
        }
    }
}

/// A small DoD-style register for the sample: risks tied to tasks, a
/// resource and the whole project, an opportunity and an issue.
fn sample_risks(p: &mut Project) {
    use crate::risks::{Dimension::*, Rating, Risk, RiskKind, RiskLink, RiskStandard, RiskStatus, RiskStep};
    let d = |m, dd| NaiveDate::from_ymd_opt(2026, m, dd);
    let task = |p: &Project, name: &str| RiskLink::Task(p.tasks.iter().find(|t| t.name == name).expect("sample task").uid);
    let rate = |l: u8, c: &[(crate::risks::Dimension, u8)]| {
        let mut r = Rating { likelihood: l, consequence: vec![] };
        for &(dim, v) in c {
            r.set(dim, v);
        }
        r
    };
    p.risk_settings.standard = RiskStandard::Dod;
    let lena = p.resource_by_name("Lena Park").map(|i| RiskLink::Resource(p.resources[i].uid));
    let risks = vec![
        Risk {
            title: "Migration corrupts legacy records".into(),
            category: "Technical".into(),
            event: "the legacy customer tables hold records that break the new schema's constraints".into(),
            consequence: "the database migration fails in production, delaying the release by up to two weeks".into(),
            cause: "years of unvalidated writes from the old admin tool".into(),
            links: vec![task(p, "Database migration")],
            owner: "Marco Ruiz".into(),
            status: RiskStatus::Handling,
            identified: d(11, 2),
            due: d(12, 4),
            rating: rate(4, &[(Cost, 2), (Schedule, 4), (Performance, 3)]),
            target: rate(1, &[(Schedule, 2)]),
            response: "Control".into(),
            response_plan: "Profile the legacy data, clean it, and rehearse the migration on a copy of production.".into(),
            steps: vec![
                RiskStep { activity: "Profile legacy data".into(), date: d(11, 13), done: true, after: rate(3, &[(Schedule, 4)]) },
                RiskStep { activity: "Clean-up scripts reviewed".into(), date: d(11, 24), done: false, after: rate(2, &[(Schedule, 3)]) },
                RiskStep { activity: "Rehearsal on prod copy".into(), date: d(12, 4), done: false, after: rate(1, &[(Schedule, 2)]) },
            ],
            cost_impact: 18_000.0,
            schedule_days: 10.0,
            ..Default::default()
        },
        Risk {
            title: "Load test misses peak traffic".into(),
            category: "Technical".into(),
            event: "performance testing uses last year's traffic profile".into(),
            consequence: "the API slows under launch-day load and needs emergency scaling".into(),
            links: vec![task(p, "Performance testing"), task(p, "Backend API")],
            owner: "Sam Okafor".into(),
            identified: d(11, 2),
            due: d(12, 11),
            rating: rate(3, &[(Cost, 2), (Performance, 4)]),
            target: rate(2, &[(Performance, 2)]),
            response: "Control".into(),
            response_plan: "Model launch traffic from marketing's forecast and test at twice that.".into(),
            cost_impact: 6_000.0,
            ..Default::default()
        },
        Risk {
            title: "Key engineer unavailable".into(),
            category: "Programmatic".into(),
            event: "Lena is pulled onto the support rotation during development".into(),
            consequence: "Frontend UI slips about a week".into(),
            links: lena.into_iter().chain([task(p, "Frontend UI")]).collect(),
            owner: "Priya Shah".into(),
            status: RiskStatus::Watch,
            identified: d(11, 2),
            rating: rate(2, &[(Schedule, 3)]),
            response: "Accept".into(),
            response_plan: "Watch the rotation schedule; swap with Marco if needed.".into(),
            schedule_days: 5.0,
            ..Default::default()
        },
        Risk {
            title: "App store review delays".into(),
            category: "Programmatic".into(),
            event: "the store review flags the new payment screens".into(),
            consequence: "the release sits in review past the announced date".into(),
            links: vec![task(p, "Production deployment")],
            owner: "Ops Team".into(),
            identified: d(11, 9),
            probability_pct: Some(20.0),
            schedule_days: 3.0,
            rating: rate(2, &[(Schedule, 4)]),
            target: rate(1, &[(Schedule, 4)]),
            response: "Avoid".into(),
            response_plan: "Submit a pre-review build with the payment screens two weeks early.".into(),
            ..Default::default()
        },
        Risk {
            title: "Vendor contract renewal".into(),
            category: "Business".into(),
            event: "the hosting vendor raises prices at the January renewal".into(),
            consequence: "hosting costs rise 20% for the year".into(),
            owner: "Project Manager".into(),
            identified: d(11, 2),
            rating: rate(3, &[(Cost, 2)]),
            response: "Transfer".into(),
            response_plan: "Lock a two-year rate with the renewal.".into(),
            cost_impact: 4_000.0,
            ..Default::default()
        },
        Risk {
            kind: RiskKind::Opportunity,
            title: "Reuse the design system".into(),
            category: "Technical".into(),
            event: "the mobile team's design system is ready before Frontend UI starts".into(),
            consequence: "Frontend UI finishes about four days sooner".into(),
            links: vec![task(p, "Frontend UI")],
            owner: "Lena Park".into(),
            identified: d(11, 5),
            rating: rate(3, &[(Schedule, 3)]),
            response: "Pursue now".into(),
            schedule_days: 4.0,
            ..Default::default()
        },
        Risk {
            kind: RiskKind::Issue,
            title: "Requirements sign-off late".into(),
            event: "product sign-off on the requirements slipped three days".into(),
            consequence: "Architecture review starts late and the planning milestone moves".into(),
            links: vec![task(p, "Define requirements")],
            owner: "Priya Shah".into(),
            identified: d(11, 6),
            rating: rate(0, &[(Schedule, 3)]),
            response: "Control".into(),
            response_plan: "Overlap the architecture review with the last day of sign-off.".into(),
            ..Default::default()
        },
    ];
    for r in risks {
        p.add_risk(r);
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn sample_schedules_cleanly() {
        let p = super::software_release();
        assert!(p.calc.errors.is_empty(), "{:?}", p.calc.errors);
        assert!(p.tasks.iter().all(|t| t.calc.start.is_some()));
        // the release milestone is critical and is the last thing to happen
        let last = p.tasks.last().unwrap();
        assert!(last.calc.critical);
        assert_eq!(last.calc.finish, p.calc.finish);
    }
}

/// A hybrid plan: a discovery phase, four two-week sprints holding Kanban
/// tickets, then launch. Dates are relative to today so that two sprints
/// have finished (velocity), one is running (burndown) and one is ahead.
pub fn agile_release() -> Project {
    agile_release_at(chrono::Local::now().naive_local())
}

pub fn agile_release_at(now: chrono::NaiveDateTime) -> Project {
    use crate::model::ResourceType;
    use chrono::{Datelike, Duration as D};
    let today = now.date();
    // after Friday's working day, anchor on the coming Monday so that
    // sprint 3 is still running (it would otherwise have just ended)
    let wd = today.weekday().num_days_from_monday() as i64;
    let week_over = wd >= 5 || (wd == 4 && now.time() >= chrono::NaiveTime::from_hms_opt(17, 0, 0).unwrap());
    let monday = if week_over { today + D::days(7 - wd) } else { today - D::days(wd) };
    let start = monday - D::weeks(6);
    let mut p = Project::new(start);
    p.title = "Mobile App 1.0".into();
    p.manager = "Product Owner".into();
    let rows: &[(&str, u32, &str)] = &[
        ("Discovery", 1, ""),
        ("User interviews", 2, "3d"),
        ("Scope & backlog", 2, "2d"),
        ("Build", 1, ""),
        ("Sprint 1", 2, "10d"),
        ("Sprint 2", 2, "10d"),
        ("Sprint 3", 2, "10d"),
        ("Sprint 4", 2, "10d"),
        ("Launch", 1, ""),
        ("App store review", 2, "5ed"),
        ("Release", 2, "0d"),
    ];
    for (name, lvl, dur) in rows {
        let i = p.append_task(name);
        p.tasks[i].outline_level = *lvl;
        if !dur.is_empty() {
            p.set_field_text(i, Field::Duration, dur).ok();
        }
    }
    p.normalize_outline();
    for (a, b) in [(1, 2), (2, 4), (4, 5), (5, 6), (6, 7), (7, 9), (9, 10)] {
        p.add_link(a, b, LinkType::FS, Lag::default()).expect("agile sample link");
    }
    for r in [1, 2] {
        p.tasks[r].percent_complete = 100.0;
    }
    for r in 4..=7 {
        p.set_sprint(r, true).expect("sprint");
    }
    for r in [0, 3, 8, 10] {
        p.tasks[r].on_timeline = true;
    }
    // team: the Dev Team carries the sprints' workload; people are labels
    let team = p.add_resource("Dev Team", ResourceType::Work);
    p.resources[team].max_units = 4.0;
    p.resources[team].std_rate = 80.0;
    p.resources[team].initials = "DEV".into();
    let mut people = vec![];
    for (n, ini) in [("Ana Lopez", "AL"), ("Ben Ito", "BI"), ("Chloe Moss", "CM"), ("Dan Novak", "DN")] {
        let i = p.add_resource(n, ResourceType::Work);
        p.resources[i].initials = ini.into();
        p.resources[i].std_rate = 80.0;
        people.push(p.resources[i].uid);
    }
    for r in 4..=7 {
        p.set_field_text(r, Field::ResourceNames, "Dev Team[400%]").ok();
    }
    p.set_field_text(1, Field::ResourceNames, "Ana Lopez").ok();
    schedule(&mut p);
    // tickets: (sprint row or backlog, title, points, column)
    let s = |r: usize, p: &Project| Some(p.tasks[r].uid);
    let plan: Vec<(Option<u32>, &str, f64, usize)> = vec![
        (s(4, &p), "Sign up with email", 5.0, 3),
        (s(4, &p), "Log in / log out", 3.0, 3),
        (s(4, &p), "Password reset", 3.0, 3),
        (s(4, &p), "App shell & navigation", 5.0, 3),
        (s(4, &p), "CI build for iOS and Android", 3.0, 3),
        (s(5, &p), "Product list", 5.0, 3),
        (s(5, &p), "Product detail page", 3.0, 3),
        (s(5, &p), "Search", 8.0, 3),
        (s(5, &p), "Image caching", 2.0, 3),
        (s(5, &p), "Offline mode", 8.0, 0),
        (s(6, &p), "Shopping cart", 5.0, 3),
        (s(6, &p), "Checkout with card", 8.0, 2),
        (s(6, &p), "Order history", 3.0, 1),
        (s(6, &p), "Push notifications", 5.0, 1),
        (s(6, &p), "Accessibility pass", 3.0, 0),
        (s(6, &p), "Crash reporting", 2.0, 3),
        (s(7, &p), "Apple Pay / Google Pay", 5.0, 0),
        (s(7, &p), "Reviews and ratings", 5.0, 0),
        (s(7, &p), "Performance tuning", 3.0, 0),
        (None, "Offline mode (carried over)", 8.0, 0),
        (None, "Dark mode", 3.0, 0),
        (None, "Wish list", 5.0, 0),
        (None, "Referral codes", 8.0, 0),
        (None, "Tablet layout", 13.0, 0),
        (None, "Localisation (FR, DE)", 5.0, 0),
    ];
    for (k, (sprint, title, pts, col)) in plan.into_iter().enumerate() {
        // "Offline mode" didn't make Sprint 2; it sits in the backlog instead
        if title == "Offline mode" {
            continue;
        }
        let id = p.add_ticket(title, sprint).expect("ticket");
        let i = p.ticket_index(id).unwrap();
        p.tickets[i].points = Some(pts);
        p.tickets[i].assignee = sprint.map(|_| people[k % people.len()]);
        p.tickets[i].column = col;
        if col == p.board.done_column() {
            // done on a working day inside its sprint (spread out), never in the future
            let row = p.tasks.iter().position(|t| Some(t.uid) == sprint).unwrap();
            let (ss, sf) = (p.tasks[row].calc.start.unwrap(), p.tasks[row].calc.finish.unwrap());
            let span = p.calendar.work_between(ss, sf);
            let frac = [0.15, 0.35, 0.5, 0.7, 0.9][k % 5];
            let at = p.calendar.add_work(ss, (span as f64 * frac) as i64).min(now - D::hours(2));
            p.tickets[i].done_at = Some(at);
        }
    }
    // the backlog was written in discovery, before the first sprint
    for t in p.tickets.iter_mut() {
        t.created = Some(start.and_hms_opt(9, 0, 0).unwrap());
    }
    // how each ticket moved across the board (the cumulative flow chart):
    // into the next column a working day or so apart, ending where it is
    let done_col = p.board.done_column();
    for k in 0..p.tickets.len() {
        let t = &p.tickets[k];
        let Some(row) = t.sprint.and_then(|s| p.index_of_uid(s)) else { continue };
        let ss = p.tasks[row].calc.start.unwrap();
        let col = t.column;
        if col == 0 {
            continue;
        }
        let end = if col >= done_col { t.done_at.unwrap_or(now) } else { now - D::hours(3) };
        let span = p.calendar.work_between(ss, end).max(60);
        let mut hist = vec![];
        for c in 1..=col {
            let frac = c as f64 / (col as f64 + 0.5) * (0.6 + 0.1 * (k % 4) as f64);
            let at = if c == col && col >= done_col { end } else { p.calendar.add_work(ss, (span as f64 * frac) as i64) };
            hist.push((at.min(end), c));
        }
        p.tickets[k].history = hist;
    }
    p.tickets[0].description = "As a new user I can create an account with my email address and a password.".into();
    // Jira-style structure: keys, epics, types, priorities, labels, links
    p.board.key_prefix = "APP".into();
    let id = |p: &Project, title: &str| p.tickets.iter().find(|t| t.title == title).map(|t| t.id).expect("sample ticket");
    let epics = [
        ("Accounts", &["Sign up with email", "Log in / log out", "Password reset"][..]),
        ("Catalog", &["Product list", "Product detail page", "Search", "Image caching", "Offline mode (carried over)", "Wish list"][..]),
        ("Checkout", &["Shopping cart", "Checkout with card", "Order history", "Apple Pay / Google Pay"][..]),
        ("Quality & release", &["App shell & navigation", "CI build for iOS and Android", "Accessibility pass", "Crash reporting", "Performance tuning"][..]),
    ];
    for (name, stories) in epics {
        let e = p.add_ticket_of(name, None, IssueType::Epic, None).expect("epic");
        for st in stories {
            let t = id(&p, st);
            p.set_ticket_parent(t, Some(e)).expect("epic child");
        }
    }
    let k = |p: &Project, title: &str| p.ticket_index(id(p, title)).unwrap();
    for t in ["CI build for iOS and Android", "Crash reporting", "Image caching", "Performance tuning"] {
        let i = k(&p, t);
        p.tickets[i].kind = IssueType::Task;
    }
    for (t, pr) in [("Checkout with card", Priority::Highest), ("Shopping cart", Priority::High), ("Push notifications", Priority::High), ("Accessibility pass", Priority::Low), ("Dark mode", Priority::Low), ("Tablet layout", Priority::Lowest)] {
        let i = k(&p, t);
        p.tickets[i].priority = pr;
    }
    for (t, ls) in [("Checkout with card", &["payments"][..]), ("Apple Pay / Google Pay", &["payments"][..]), ("Search", &["backend"][..]), ("Push notifications", &["backend", "ios"][..]), ("Accessibility pass", &["a11y"][..])] {
        let i = k(&p, t);
        p.tickets[i].labels = ls.iter().map(|x| x.to_string()).collect();
    }
    let checkout = id(&p, "Checkout with card");
    for (title, col) in [("Card form UI", 3), ("3-D Secure flow", 1), ("Payment error states", 0)] {
        let st = p.add_ticket_of(title, None, IssueType::Subtask, Some(checkout)).expect("sub-task");
        p.move_ticket(st, p.ticket(checkout).unwrap().sprint, col, None).expect("sub-task column");
        if col == p.board.done_column() {
            let i = p.ticket_index(st).unwrap();
            p.tickets[i].done_at = Some(now - D::days(1));
        }
    }
    let bug = p.add_ticket_of("Cart badge doesn't update after removing an item", None, IssueType::Bug, Some(id(&p, "Checkout"))).expect("bug");
    let i = p.ticket_index(bug).unwrap();
    p.tickets[i].points = Some(2.0);
    p.tickets[i].priority = Priority::High;
    p.add_ticket_link(id(&p, "Shopping cart"), LinkKind::Blocks, checkout).expect("link");
    p.add_ticket_link(checkout, LinkKind::Blocks, id(&p, "Apple Pay / Google Pay")).expect("link");
    p.add_ticket_link(id(&p, "Push notifications"), LinkKind::Relates, id(&p, "Order history")).expect("link");
    p.add_ticket_link(bug, LinkKind::Relates, id(&p, "Shopping cart")).expect("link");
    // Jira's sprint lifecycle: sprints 1 and 2 were started and completed,
    // sprint 3 is running; WIP limits on the middle columns
    for (r, goal) in [(4, "Users can sign up and log in on both platforms"), (5, "Browse and search the catalog"), (6, "Customers can pay for an order")] {
        let uid = p.tasks[r].uid;
        let start = p.tasks[r].calc.start.unwrap();
        p.start_sprint(uid, goal, start).expect("start sprint");
        let fin = p.tasks[r].calc.finish.unwrap();
        if fin < now {
            p.complete_sprint(uid, None, fin).expect("complete sprint");
        }
    }
    p.board.wip = vec![None, Some(3), Some(2), None];
    // board ↔ schedule dependencies: a task waiting on an epic, and a story
    // waiting on a task (planned a sprint too early, so it's flagged)
    let partners = p.append_task("Partners");
    let contract = p.append_task("Payment provider contract");
    let faq = p.append_task("Payment FAQ & support macros");
    p.tasks[contract].outline_level = 2;
    p.tasks[faq].outline_level = 2;
    p.tasks[partners].outline_level = 1;
    p.normalize_outline();
    p.set_field_text(contract, Field::Duration, "40d").ok();
    p.set_field_text(faq, Field::Duration, "3d").ok();
    p.set_field_text(contract, Field::ResourceNames, "Ben Ito[20%]").ok();
    schedule(&mut p);
    p.set_percent_complete(contract, 70.0).ok();
    let checkout_epic = id(&p, "Checkout");
    p.add_board_dep(faq, checkout_epic, Lag::default()).expect("board dep");
    let contract_uid = p.tasks[contract].uid;
    p.add_ticket_task_dep(id(&p, "Apple Pay / Google Pay"), contract_uid).expect("task dep");
    schedule(&mut p);
    // releases: 1.0 ships what's planned (behind the "Release" milestone),
    // 1.1 collects the backlog
    let launch = p.tasks[10].calc.finish.map(|f| f.date());
    let v1 = p.add_release("1.0", launch).expect("release");
    let v11 = p.add_release("1.1", launch.map(|d| d + D::weeks(6))).expect("release");
    let in_sprints: Vec<u32> = p.tickets.iter().filter(|t| t.kind.is_standard() && t.sprint.is_some()).map(|t| t.id).collect();
    for t in in_sprints {
        p.set_ticket_release(t, Some(v1)).expect("fix version");
    }
    for t in ["Dark mode", "Wish list", "Tablet layout"] {
        p.set_ticket_release(id(&p, t), Some(v11)).expect("fix version");
    }
    p.update_release(v1, "1.0", "First public release on the App Store and Google Play.", None, launch).expect("release");
    let release_uid = p.tasks[10].uid;
    p.set_release_task(v1, Some(release_uid)).expect("release milestone");
    schedule(&mut p);
    p
}

use chrono::NaiveDate;
use projectfcg::{
    app::{
        analysis_ui::{self, Tool},
        sample, ProjectFcgApp,
    },
    duration::{Duration, Lag},
    model::LinkType,
    risks::{Risk, RiskKind, RiskLink, RiskStandard, RiskStatus},
    schedule,
    simulation::{Estimate, Options, Run},
    Project,
};
fn date(d: u32) -> NaiveDate {
    NaiveDate::from_ymd_opt(2026, 1, d).unwrap()
}
fn plan() -> Project {
    let mut p = Project::new(date(5));
    for name in ["Build", "Ship"] {
        let i = p.append_task(name);
        p.set_duration(i, Duration::days(2., &p.settings.durations))
            .unwrap();
    }
    p.add_link(
        0,
        1,
        LinkType::FS,
        Lag::parse("", &p.settings.durations).unwrap(),
    )
    .unwrap();
    schedule(&mut p);
    p
}
fn fixed() -> Options {
    Options {
        trials: 40,
        fallback: Estimate {
            low: 100,
            high: 100,
        },
        ..Default::default()
    }
}
#[test]
fn correlated_risk_applies_once_per_link_across_weekend() {
    let mut p = plan();
    let a = p.tasks[0].uid;
    let b = p.tasks[1].uid;
    p.risks.push(Risk {
        links: vec![RiskLink::Task(a), RiskLink::Task(a), RiskLink::Task(b)],
        schedule_days: 1.,
        probability_pct: Some(50.),
        ..Default::default()
    });
    let f = Run::new(&p, fixed()).unwrap().finish().unwrap();
    assert!(f.dates().iter().all(|d| *d == date(8) || *d == date(12)));
    assert!(f.probability(date(8)) > 0. && f.probability(date(8)) < 1.);
    assert_eq!(f.effects[0].difference, Some(4.0));
    assert_eq!(f.probability(date(7)), 0.);
    assert_eq!(f.probability(date(12)), 1.);
    p.risks[0].kind = RiskKind::Issue;
    assert_eq!(
        Run::new(&p, fixed())
            .unwrap()
            .finish()
            .unwrap()
            .percentile(0),
        date(12)
    );
    p.risks[0].kind = RiskKind::Opportunity;
    p.risks[0].probability_pct = Some(100.);
    assert_eq!(
        Run::new(&p, fixed())
            .unwrap()
            .finish()
            .unwrap()
            .percentile(100),
        date(6)
    );
    p.risks[0].status = RiskStatus::Closed;
    assert_eq!(
        Run::new(&p, fixed())
            .unwrap()
            .finish()
            .unwrap()
            .percentile(50),
        date(8)
    );
}
#[test]
fn sample_repeats_and_accounts_for_risks() {
    let p = sample::software_release();
    let original = projectfcg::io::to_json(&p).unwrap();
    assert_eq!(p.tasks.iter().filter(|t| t.estimate.is_some()).count(), 8);
    let opts = Options {
        trials: 1000,
        ..Default::default()
    };
    let f = Run::new(&p, opts).unwrap().finish().unwrap();
    let again = Run::new(&projectfcg::io::from_json(&original).unwrap(), opts)
        .unwrap()
        .finish()
        .unwrap();
    assert_eq!(again, f);
    assert_eq!(original, projectfcg::io::to_json(&p).unwrap());
    assert!(f.events >= 4);
    assert!(f.percentile(50) < f.percentile(90));
    assert!(f.percentile(90) <= f.percentile(95));
    let no_events = Run::new(
        &p,
        Options {
            risks: false,
            ..opts
        },
    )
    .unwrap()
    .finish()
    .unwrap();
    println!(
        "Sample P50 {} P80 {} P90 {} P95 {}. P80 excluding events {}",
        f.percentile(50),
        f.percentile(80),
        f.percentile(90),
        f.percentile(95),
        no_events.percentile(80)
    );
    assert!(f.percentile(80) > no_events.percentile(80));
}
#[test]
fn incomplete_work_and_bad_inputs() {
    let mut p = plan();
    p.tasks[0].percent_complete = 100.;
    p.tasks[1].active = false;
    assert!(Run::new(&p, fixed()).is_err());
    p.tasks[1].active = true;
    p.tasks[1].estimate = Some(Estimate { low: 200, high: 10 });
    assert!(Run::new(&p, fixed()).is_err());
    assert!(p.sanitize() > 0);
    assert_eq!(p.tasks[1].estimate, None);
    let mut risk = Risk {
        standard: Some(RiskStandard::Pmi),
        ..Default::default()
    };
    risk.rating.likelihood = 255;
    assert_eq!(p.risk_probability(&risk), 0.9);
    let mut r = Run::new(&p, fixed()).unwrap();
    assert!(!r.step().unwrap());
    assert_eq!(r.count(), 1);
    assert_eq!(r.finish().unwrap().drivers, vec![(1, 40)]);
    p.finish_date = p.calc.finish;
    assert!(Run::new(&p, fixed()).is_err());
}
#[test]
fn estimates_undo_and_reports_render_headlessly() {
    let mut app = ProjectFcgApp::new(sample::software_release());
    app.use_portal = false;
    app.prefs_path = None;
    let original = app.project.tasks[5].estimate;
    app.edit_project("Estimate", |p| {
        p.tasks[5].estimate = None;
        Ok(())
    })
    .unwrap();
    app.history.undo(&mut app.project).unwrap();
    assert_eq!(app.project.tasks[5].estimate, original);
    let ctx = egui::Context::default();
    use Tool::*;
    for tool in [
        MonteCarlo, Changes, Scenarios, Quality, Executive, Capacity, Portfolio, CashFlow,
    ] {
        analysis_ui::open(&mut app, tool);
        for _ in 0..2 {
            let input = egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(
                    egui::Pos2::ZERO,
                    egui::vec2(900., 640.),
                )),
                ..Default::default()
            };
            let mut output = ctx.run_ui(input, |ui| app.frame(ui));
            output.textures_delta.clear();
            assert_eq!(app.analysis.tab, Some(tool));
        }
    }
}

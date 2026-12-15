use chrono::NaiveDate;
use projectfcg::app::ProjectFcgApp;
use projectfcg::model::Project;
use projectfcg::scenarios::{self, ChangeRequest, ChangeStatus};

fn app() -> ProjectFcgApp {
    ProjectFcgApp::new(Project::new(NaiveDate::from_ymd_opt(2026, 1, 5).unwrap()))
}

#[test]
fn snapshots_are_non_recursive_and_restore_is_undoable() {
    let mut app = app();
    app.project.title = "Original".into();
    let id = scenarios::capture(&mut app, "Baseline", "Before the change").unwrap();
    let record = app
        .project
        .planning
        .scenarios
        .iter()
        .find(|s| s.id == id)
        .unwrap();
    let embedded = projectfcg::io::from_json(&record.snapshot).unwrap();
    assert!(embedded.planning.is_empty());

    app.edit_project("Rename", |p| {
        p.title = "Alternative".into();
        Ok(())
    })
    .unwrap();
    app.project.planning.changes.push(ChangeRequest {
        id: 1,
        title: "Keep this register entry".into(),
        owner: "A. Owner".into(),
        requested_on: Some(NaiveDate::from_ymd_opt(2026, 1, 6).unwrap()),
        status: ChangeStatus::Proposed,
        ..Default::default()
    });

    scenarios::restore_scenario(&mut app, id).unwrap();
    assert_eq!(app.project.title, "Original");
    assert_eq!(app.project.planning.changes.len(), 1);
    assert_eq!(app.project.planning.scenarios.len(), 1);
    assert!(app.history.can_undo());
    app.history.undo(&mut app.project).unwrap();
    assert_eq!(app.project.title, "Alternative");
}

#[test]
fn seeded_scenario_is_a_distinct_alternative_and_seed_is_idempotent() {
    let mut p = Project::new(NaiveDate::from_ymd_opt(2026, 1, 5).unwrap());
    p.append_task("Performance testing");
    scenarios::seed(&mut p);
    let snapshot = p.planning.scenarios[0].snapshot.clone();
    scenarios::seed(&mut p);
    assert_eq!(p.planning.scenarios.len(), 1);
    assert_eq!(p.planning.changes.len(), 1);
    assert_eq!(p.planning.scenarios[0].snapshot, snapshot);
    assert!(projectfcg::io::from_json(&snapshot)
        .unwrap()
        .planning
        .is_empty());
}

#[test]
fn damaged_snapshot_cannot_replace_current_plan() {
    let mut app = app();
    let id = scenarios::capture(&mut app, "Prior", "").unwrap();
    app.project.planning.scenarios[0].snapshot = "{".into();
    let before = projectfcg::io::to_json(&app.project).unwrap();
    assert!(scenarios::restore_scenario(&mut app, id).is_none());
    assert_eq!(before, projectfcg::io::to_json(&app.project).unwrap());
}

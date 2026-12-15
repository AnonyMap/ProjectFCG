use chrono::NaiveDate;
use projectfcg::{
    app::{print, sample, ProjectFcgApp},
    exchange,
    model::ResourceType,
    ops::Field,
    schedule, Project,
};
fn plan() -> Project {
    Project::new(NaiveDate::from_ymd_opt(2026, 1, 5).unwrap())
}
#[test]
fn first_phase_includes_project_summary() {
    let mut a = ProjectFcgApp::new(sample::software_release());
    a.view.project_summary = true;
    let opts = print::PrintOptions {
        break_phases: true,
        ..Default::default()
    };
    assert_eq!(
        print::page_ranges(&a, &opts, &a.display_rows()),
        vec![0..5, 5..10, 10..14, 14..19]
    );
}
#[test]
fn calendar_id_survives_rename_reschedule_and_save() {
    let mut a = ProjectFcgApp::new(sample::software_release());
    let ids = |p: &Project| {
        exchange::calendar(p)
            .lines()
            .filter(|s| s.starts_with("UID:"))
            .map(str::to_owned)
            .collect::<Vec<_>>()
    };
    let before = ids(&a.project);
    a.project.title.push_str(" v2");
    a.project.start += chrono::Duration::days(1);
    schedule(&mut a.project);
    let restored =
        projectfcg::io::from_json(&projectfcg::io::to_json(&a.project).unwrap()).unwrap();
    let after = ids(&restored);
    assert!(!before.is_empty());
    assert_eq!(before, after);
    assert_ne!(restored.calendar_id, plan().calendar_id);
}
#[test]
fn currency_is_consistent_without_losing_precision_on_edit() {
    let mut p = plan();
    let i = p.append_task("Meeting");
    let r = p.add_resource("Travel", ResourceType::Cost);
    p.assign(i, p.resources[r].uid, 1.).unwrap();
    p.assignments[0].cost = 1234.5;
    p.settings.currency_symbol = "€".into();
    p.settings.currency_after = true;
    p.settings.currency_digits = 0;
    schedule(&mut p);
    assert_eq!(p.settings.money(p.tasks[0].calc.cost), "1,235 €");
    assert_eq!(p.resource_names_text(i), "Travel[1,235 €]");
    let text = projectfcg::app::columns::edit_text(
        &p,
        0,
        projectfcg::app::columns::ColumnId::ResourceNames,
    );
    p.set_resource_names_text(i, &text).unwrap();
    assert_eq!(p.assignments[0].cost, 1234.5);
}
#[test]
fn inserted_work_preserves_the_source_saturday_shift() {
    let mut p = plan();
    p.calendar.week[5] = p.calendar.week[0].clone();
    let row = p.append_task("Build");
    p.set_field_text(row, Field::Duration, "6d").unwrap();
    let r = p.add_resource("Crew", ResourceType::Work);
    p.assign(row, p.resources[r].uid, 1.).unwrap();
    schedule(&mut p);
    let mut master = plan();
    let i = master.insert_project(&p).unwrap();
    schedule(&mut master);
    assert!(master.calc.errors.is_empty());
    assert_eq!(
        p.tasks[row].calc.finish.unwrap().date(),
        NaiveDate::from_ymd_opt(2026, 1, 10).unwrap()
    );
    assert_eq!(p.tasks[row].calc.finish, master.tasks[i + 1].calc.finish);
}
#[test]
fn elapsed_weekend_work_and_cash_flow_are_conserved() {
    let mut p = plan();
    let i = p.append_task("Test");
    p.set_field_text(i, Field::Duration, "2ed").unwrap();
    p.set_mode(i, projectfcg::model::TaskMode::Manual);
    p.set_start(
        i,
        NaiveDate::from_ymd_opt(2026, 1, 10)
            .unwrap()
            .and_hms_opt(0, 0, 0)
            .unwrap(),
    )
    .unwrap();
    let r = p.add_resource("Crew", ResourceType::Work);
    p.resources[r].std_rate = 100.;
    p.assign(i, p.resources[r].uid, 1.).unwrap();
    schedule(&mut p);
    assert_eq!(p.calc.total_cost, 4800.);
    assert!(projectfcg::reports::cash_flow(&p).contains("2026-01  $4,800.00"));
    assert!(projectfcg::reports::capacity(&p).contains("allocated 48.0h"));
}
#[test]
fn scenario_comparison_recalculates_without_mutating_manual_plan() {
    let mut p = plan();
    let i = p.append_task("Test");
    p.set_field_text(i, Field::Duration, "1d").unwrap();
    schedule(&mut p);
    let mut a = ProjectFcgApp::new(p);
    projectfcg::scenarios::capture(&mut a, "Before", "").unwrap();
    let saved = projectfcg::io::from_json(&a.project.planning.scenarios[0].snapshot).unwrap();
    a.auto_calc = false;
    a.edit_project("Extend", |p| p.set_field_text(i, Field::Duration, "11d"))
        .unwrap();
    let original = a.project.calc.finish;
    let report = a.compare_scheduled(&saved);
    assert_eq!(a.project.calc.finish, original);
    schedule(&mut a.project);
    assert_ne!(a.project.calc.finish, original);
    assert_eq!(a.project.compare_project(&saved), report);
}

#[test]
fn split_work_leaves_gaps_in_calendar() {
    let mut p = plan();
    p.append_task("Build");
    p.set_field_text(0, Field::Duration, "2d").unwrap();
    p.set_pauses(0, "1d + 1d").unwrap();
    schedule(&mut p);
    let ics = exchange::calendar(&p);
    assert_eq!(ics.matches("BEGIN:VEVENT").count(), 2);
    assert!(ics.contains("DTEND:20260105T170000"));
    assert!(ics.contains("DTSTART:20260107T080000"));
}

#[test]
fn excel_progress_uses_predecessor_dates_and_summary_rollups() {
    let mut p = sample::software_release();
    p.set_percent_complete(2, 100.).unwrap();
    schedule(&mut p);
    let q = exchange::read_workbook(&exchange::workbook(&p).unwrap()).unwrap();
    assert_ne!(p.tasks[2].calc.start, Some(p.start));
    assert_eq!(q.tasks[2].actual_start, p.tasks[2].calc.start);
    assert_eq!(q.tasks[2].actual_finish, p.tasks[2].calc.finish);
    assert_eq!(q.tasks[0].actual_start, None);
    assert_eq!(
        p.tasks[0].calc.percent_complete,
        q.tasks[0].calc.percent_complete
    );
}

#[test]
fn excel_rejects_ambiguous_predecessors_after_blank_rows() {
    use std::io::{Cursor, Read, Write};
    let bytes = exchange::workbook(&sample::software_release()).unwrap();
    let mut source = zip::ZipArchive::new(Cursor::new(bytes)).unwrap();
    let mut out = zip::ZipWriter::new(Cursor::new(Vec::new()));
    for i in 0..source.len() {
        let mut f = source.by_index(i).unwrap();
        out.start_file(f.name(), zip::write::SimpleFileOptions::default())
            .unwrap();
        let mut xml = String::new();
        f.read_to_string(&mut xml).unwrap();
        if f.name().ends_with("sheet1.xml") {
            xml = xml.replace("<row r=\"3\">", "<row r=\"4\">");
        }
        out.write_all(xml.as_bytes()).unwrap();
    }
    assert!(exchange::read_workbook(&out.finish().unwrap().into_inner())
        .unwrap_err()
        .contains("gap"));
}

#[test]
fn quit_during_leveling_does_not_reopen_the_same_prompt() {
    let mut app = ProjectFcgApp::new(sample::software_release());
    app.dirty = true;
    app.project_tab(sample::agile_release(), false);
    app.start_level_job(None);
    let ctx = egui::Context::default();
    app.guarded(projectfcg::app::PendingAction::Quit, &ctx);
    assert!(app.pending.is_none() && !app.dialogs.save_prompt);
    assert!(app.workspace.tabs[0].dirty);
    app.cancel_level_job();
}

#[test]
fn headerless_pages_start_column_rules_at_the_frame() {
    let a = ProjectFcgApp::new(sample::software_release());
    let opts = print::PrintOptions {
        header_every_page: false,
        rows_per_page: 9,
        ..Default::default()
    };
    let pdf = print::print_pdf(&a, &opts);
    let marker = b"/Filter /FlateDecode >>\nstream\n";
    let offset = pdf
        .windows(marker.len())
        .rposition(|chunk| chunk == marker)
        .unwrap()
        + marker.len();
    let ops = miniz_oxide::inflate::decompress_to_vec_zlib(&pdf[offset..]).unwrap();
    let drawing = String::from_utf8_lossy(&ops);
    // Letter landscape, in PDF coordinates. The first rule starts 50pt
    // from the left and 36pt from the top of the continuation page.
    assert!(drawing.contains("0.40 w 50.00 576.00 m"));
    assert!(!drawing.contains("0.40 w 50.00 602.00 m"));
}

#[test]
fn legacy_documents_have_repeatable_calendar_ids() {
    let mut envelope: serde_json::Value =
        serde_json::from_str(&projectfcg::io::to_json(&plan()).unwrap()).unwrap();
    envelope["project"]
        .as_object_mut()
        .unwrap()
        .remove("calendar_id");
    let old = envelope.to_string();
    let p = projectfcg::io::from_json(&old).unwrap();
    let q = projectfcg::io::from_json(&old).unwrap();
    assert_ne!(p.calendar_id, 0);
    assert_eq!(p.calendar_id, q.calendar_id);
}

#[test]
fn moved_file_keeps_its_tab_reservation() {
    let dir = std::env::temp_dir().join(projectfcg::recovery::new_session_id());
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("first.pfcg");
    let moved = dir.join("moved.pfcg");
    let mut app = ProjectFcgApp::new(sample::software_release());
    assert!(app.save_to(path.clone()));
    let original = std::fs::read(&path).unwrap();
    app.project_tab(sample::agile_release(), true);
    std::fs::rename(&path, &moved).unwrap();
    assert!(!app.save_to(dir.join("./first")));
    assert!(app.dirty && app.path.is_none() && !path.exists());
    assert_eq!(std::fs::read(&moved).unwrap(), original);
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn autosave_never_writes_another_tabs_destination() {
    let dir = std::env::temp_dir().join(projectfcg::recovery::new_session_id());
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("plan.pfcg");
    let mut app = ProjectFcgApp::new(sample::software_release());
    assert!(app.save_to(path.clone()));
    let original = std::fs::read(&path).unwrap();
    app.project_tab(sample::agile_release(), true);
    // Simulate a collision created before the ownership check was added.
    app.path = Some(path.clone());
    app.prefs.autosave = true;
    app.autosave.delay = std::time::Duration::ZERO;
    let ctx = egui::Context::default();
    ctx.run_ui(Default::default(), |ui| app.frame(ui))
        .drop_without_applying_deltas();
    assert!(app.dirty && app.autosave.paused, "{}", app.status);
    assert_eq!(std::fs::read(&path).unwrap(), original);
    assert!(app.save_to(dir.join("different.pfcg")));
    assert!(!app.autosave.paused);
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn excel_allows_blank_names_and_preserves_day_week_and_partial_minutes() {
    use projectfcg::duration::{DurUnit, Duration};
    let mut p = plan();
    p.settings.durations.minutes_per_day = 360;
    p.settings.durations.minutes_per_week = 1800;
    p.settings.durations.days_per_month = 18;
    for (name, duration) in [
        ("", Duration::days(2., &p.settings.durations)),
        ("Partial", Duration::from_minutes(361, DurUnit::Day)),
        ("Week", Duration::from_minutes(1800, DurUnit::Week)),
    ] {
        let i = p.append_task(name);
        p.set_duration(i, duration).unwrap();
    }
    p.set_predecessors_text(1, "1FS+1d").unwrap();
    schedule(&mut p);
    let q = exchange::read_workbook(&exchange::workbook(&p).unwrap()).unwrap();
    assert_eq!(q.tasks[0].name, "");
    assert_eq!(q.tasks[0].duration.minutes, 720);
    assert_eq!(q.settings.durations, p.settings.durations);
    for (a, b) in p.tasks.iter().zip(q.tasks.iter()) {
        assert_eq!(a.duration.minutes, b.duration.minutes);
        assert_eq!(a.calc.start, b.calc.start);
        assert_eq!(a.calc.finish, b.calc.finish);
    }
}

#[test]
fn independent_calendar_ids_survive_save_as_undo_and_failure() {
    let dir = std::env::temp_dir().join(projectfcg::recovery::new_session_id());
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("original.pfcg");
    let copy = dir.join("copy.pfcg");
    let mut app = ProjectFcgApp::new(sample::software_release());
    let first = app.project.calendar_id;
    assert!(app.save_to(path.clone()));
    app.edit_project("Manager", |p| {
        p.manager = "Ada".into();
        Ok(())
    })
    .unwrap();
    assert!(app.save_to(path.clone()));
    assert_eq!(first, app.project.calendar_id);
    assert!(!app.save_to(dir.join("missing/copy.pfcg")));
    assert_eq!(first, app.project.calendar_id);
    assert!(app.save_to(copy.clone()));
    let second = projectfcg::io::load(&copy).unwrap().calendar_id;
    assert_ne!(first, second);
    app.history.undo(&mut app.project).unwrap();
    assert_eq!(second, app.project.calendar_id);
    app.project_tab(projectfcg::io::load(&copy).unwrap(), true);
    assert_ne!(app.project.calendar_id, second);
    let events = exchange::calendar(&app.workspace.tabs[0].project);
    assert!(exchange::calendar(&app.project)
        .lines()
        .filter(|s| s.starts_with("UID:"))
        .all(|s| !events.contains(s)));
    std::fs::remove_dir_all(dir).unwrap();
}

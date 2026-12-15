use projectfcg::{
    app::{
        commands::Command,
        print, sample,
        workspace::{self, Panel},
        PendingAction, ProjectFcgApp,
    },
    exchange, Project,
};
fn app() -> ProjectFcgApp {
    let mut a = ProjectFcgApp::new(sample::software_release());
    a.use_portal = false;
    a.prefs_path = None;
    a
}
#[test]
fn workbook_roundtrip_and_exchange_formats() {
    let mut p = sample::software_release();
    p.tasks[2].notes = "Line 1 & <test>\nLine 2, hello; ".repeat(7);
    p.tasks[2].name = "=A1 + B2 & <literal>".to_string();
    let bytes = exchange::workbook(&p).unwrap();
    let q = exchange::read_workbook(&bytes).unwrap();
    assert_eq!(
        q.calendar_id,
        exchange::read_workbook(&bytes).unwrap().calendar_id
    );
    assert_eq!(q.tasks.len(), p.tasks.len());
    assert_eq!(q.start, p.start);
    for (i, t) in p.tasks.iter().enumerate() {
        let s = &q.tasks[i];
        assert_eq!(t.name, s.name);
        assert_eq!(t.notes, s.notes);
        assert_eq!(t.outline_level, s.outline_level);
        assert_eq!(p.predecessors_text(i), q.predecessors_text(i));
        assert_eq!(t.fixed_cost, s.fixed_cost);
        assert_eq!(t.percent_complete, s.percent_complete);
    }
    let ics = exchange::calendar(&p);
    assert_eq!(ics.matches("BEGIN:VEVENT").count(), 14);
    assert!(ics.split("\r\n").all(|s| s.len() <= 75));
    let svg = exchange::timeline(&p).unwrap();
    assert!(roxmltree::Document::parse(&svg).is_ok());
    assert!(svg.contains("Release 2.0 shipped"));
    assert!(exchange::read_workbook(b"bad").is_err());
    if let Ok(dir) = std::env::var("FCG_TEST_EXCHANGE") {
        let dir = std::path::Path::new(&dir);
        std::fs::write(dir.join("tasks.xlsx"), bytes).unwrap();
        std::fs::write(dir.join("tasks.ics"), ics).unwrap();
        std::fs::write(dir.join("tasks.svg"), svg).unwrap();
        let other =
            exchange::read_workbook(&std::fs::read(dir.join("other.xlsx")).unwrap()).unwrap();
        assert_eq!(other.tasks[0].name, "Design");
        assert_eq!(other.tasks[0].duration.minutes, 960);
    }
}
#[test]
fn tabs_keep_separate_history_and_confirm_unsaved_quit() {
    let mut a = app();
    let ctx = egui::Context::default();
    a.edit_project("Manager", |p| {
        p.manager = "Ada".into();
        Ok(())
    })
    .unwrap();
    a.project_tab(Project::new(a.project.start.date()), false);
    assert_eq!(a.workspace.tabs.len(), 1);
    assert!(!a.history.can_undo());
    a.replace_project(sample::agile_release(), None);
    assert_eq!(a.workspace.tabs.len(), 1);
    a.guarded(PendingAction::Quit, &ctx);
    assert!(a.dialogs.save_prompt);
    assert_eq!(a.project.manager, "Ada");
    assert!(a.history.can_undo());
    assert_eq!(a.workspace.index, 0);
}
#[test]
fn version_browser_and_duplicate_tab_guard() {
    let mut a = app();
    let dir = std::env::temp_dir().join(projectfcg::recovery::new_session_id());
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("test.pfcg");
    assert!(a.save_to(path.clone()));
    let old = a.project.manager.clone();
    a.project.manager = "Grace".into();
    assert!(a.save_to(path.clone()));
    let versions = workspace::versions(&a);
    assert_eq!(versions.len(), 1);
    let old_p = projectfcg::io::load(&versions[0].1).unwrap();
    assert_eq!(old_p.manager, old);
    a.project_tab(old_p, true);
    assert!(a.path.is_none());
    assert!(!a.save_to(path.clone()));
    assert_eq!(projectfcg::io::load(&path).unwrap().manager, "Grace");
    std::fs::remove_dir_all(dir).unwrap();
}
#[test]
fn rectangular_paste_and_fill_are_atomic() {
    let mut a = ProjectFcgApp::default();
    a.select_index(0);
    a.active_col = 2;
    assert!(a.paste_cells("One\t2d\r\nTwo\t3d"));
    let old = projectfcg::io::to_json(&a.project).unwrap();
    a.select_index(0);
    assert!(!a.paste_cells("First\t4d\nSecond\tbroken"));
    assert_eq!(projectfcg::io::to_json(&a.project).unwrap(), old);
    a.move_active(1, 1, true);
    a.execute(Command::FillDown, &egui::Context::default());
    assert_eq!(a.project.tasks[1].name, "One");
    assert_eq!(a.project.tasks[1].duration.minutes, 960);
    a.history.undo(&mut a.project).unwrap();
    assert_eq!(a.project.tasks[1].name, "Two");
}
#[test]
fn layouts_and_print_breaks() {
    let mut a = app();
    a.columns[2].width = 323.;
    a.gantt.ppd = 25.;
    a.save_layout("Standup");
    let json = serde_json::to_string(&a.prefs).unwrap();
    a.prefs = serde_json::from_str(&json).unwrap();
    a.columns[2].width = 42.;
    a.gantt.ppd = 12.;
    a.workspace.first_col = Some(4);
    a.load_layout("Standup", &egui::Context::default());
    assert_eq!(a.workspace.first_col, None);
    assert_eq!(a.columns[2].width, 323.);
    assert_eq!(a.gantt.ppd, 25.);
    let mut o = print::PrintOptions {
        break_phases: true,
        ..Default::default()
    };
    assert_eq!(
        print::page_ranges(&a, &o, &a.display_rows()),
        vec![0..4, 4..9, 9..13, 13..18]
    );
    o.rows_per_page = 3;
    assert!(print::page_ranges(&a, &o, &a.display_rows())
        .iter()
        .all(|r| r.len() <= 3));
    assert!(print::print_pdf(&a, &o).starts_with(b"%PDF"));
}
#[test]
fn custom_money_and_number_roundtrip() {
    let mut p = sample::software_release();
    let s = &mut p.settings;
    s.currency_symbol = "EUR".into();
    s.currency_after = true;
    s.currency_digits = 3;
    s.number_digits = 4;
    assert_eq!(s.money(-1234.125), "-1,234.125 EUR");
    assert_eq!(
        projectfcg::resources::parse_money("-1,234.125 EUR", "EUR").unwrap(),
        -1234.125
    );
    assert_eq!(s.number(1.12345), "1.1235");
    let saved = projectfcg::io::from_json(&projectfcg::io::to_json(&p).unwrap()).unwrap();
    assert_eq!(p.settings, saved.settings);
}
#[test]
fn dialogs_and_preview_render() {
    let ctx = egui::Context::default();
    let mut a = app();
    a.project_tab(sample::software_release(), false);
    for tool in [
        Some(Panel::Keys),
        Some(Panel::Layouts),
        Some(Panel::Reports),
        Some(Panel::History),
        None,
    ] {
        a.workspace.panel = None;
        if let Some(t) = tool {
            a.open_workspace(t)
        } else {
            a.open_print_dialog();
            a.dialogs.print.as_mut().unwrap().preview = true;
        }
        for _ in 0..2 {
            let mut out = ctx.run_ui(
                egui::RawInput {
                    screen_rect: Some(egui::Rect::from_min_size(
                        egui::Pos2::ZERO,
                        egui::vec2(1200., 760.),
                    )),
                    ..Default::default()
                },
                |ui| a.frame(ui),
            );
            out.textures_delta.clear();
        }
    }
}

#[test]
fn recovery_writes_follow_document_lifetime() {
    let mut a = app();
    let dir = std::env::temp_dir().join(projectfcg::recovery::new_session_id());
    let rec = projectfcg::recovery::Recovery::new(dir.clone());
    a.safety.enable(rec, dir.clone());
    a.edit_project("Owner", |p| {
        p.manager = "Previous owner".into();
        Ok(())
    })
    .unwrap();
    assert!(a.write_recovery_now());
    let old = a.safety.session.clone();
    a.replace_project(sample::software_release(), None);
    a.dirty = true;
    assert_ne!(a.safety.session, old);
    assert!(a.write_recovery_now());
    let copy = dir.join(format!("{}.pfcg", a.safety.session));
    assert_eq!(
        projectfcg::io::load(&copy).unwrap().manager,
        a.project.manager
    );
    a.project_tab(sample::agile_release(), true);
    assert_ne!(a.safety.session, a.workspace.tabs[0].safety.session);
    a.session_closing();
    assert!(!copy.exists());
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn switching_and_closing_preserves_tab_order() {
    let mut a = app();
    for n in 1..4 {
        let mut p = Project::new(a.project.start.date());
        p.title = n.to_string();
        a.project_tab(p, false);
    }
    for n in [1, 2, 3, 2, 1] {
        a.switch_tab(n);
        assert_eq!(a.project.title, n.to_string());
    }
    a.close_current_tab();
    assert_eq!(a.project.title, "2");
    a.switch_tab(2);
    assert_eq!(a.project.title, "3");
}

#[test]
fn custom_shortcut_opens_layouts() {
    let mut a = app();
    a.prefs
        .workspace
        .shortcuts
        .insert("K".into(), "layouts".into());
    let modifiers = egui::Modifiers {
        ctrl: true,
        command: true,
        shift: true,
        ..Default::default()
    };
    let input = egui::RawInput {
        events: vec![egui::Event::Key {
            key: egui::Key::K,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers,
        }],
        ..Default::default()
    };
    let ctx = egui::Context::default();
    let mut output = ctx.run_ui(input, |ui| a.frame(ui));
    output.textures_delta.clear();
    assert_eq!(a.workspace.panel, Some(Panel::Layouts));
}

#[test]
fn saved_report_refreshes_with_project() {
    let mut a = app();
    a.prefs
        .workspace
        .templates
        .insert("Review".into(), workspace::Template::default());
    let saved: workspace::Saved =
        serde_json::from_str(&serde_json::to_string(&a.prefs.workspace).unwrap()).unwrap();
    let t = &saved.templates["Review"];
    assert!(t.render(&a.project).contains(&a.project.title));
    a.project.title = "Updated plan".into();
    assert!(t.render(&a.project).contains("Updated plan"));
}

#[test]
fn paste_handles_multiline_quoted_cells() {
    let mut a = ProjectFcgApp::default();
    a.select_index(0);
    a.active_col = 2;
    assert!(a.paste_cells("\"Design\nfor \"\"A\"\"\"\t2d\r\nReview\t1d"));
    assert_eq!(a.project.tasks[0].name, "Design\nfor \"A\"");
    assert_eq!(a.project.tasks[1].name, "Review");
}

#[test]
fn task_workbook_excludes_board_only_links() {
    let p = sample::agile_release();
    assert!(p.tasks.iter().any(|t| !t.board_deps.is_empty()));
    let q = exchange::read_workbook(&exchange::workbook(&p).unwrap()).unwrap();
    assert_eq!(p.tasks.len(), q.tasks.len());
    for (source, imported) in p.tasks.iter().zip(&q.tasks) {
        assert_eq!(source.predecessors.len(), imported.predecessors.len());
    }
}

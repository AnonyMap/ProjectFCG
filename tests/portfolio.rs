use projectfcg::{model::ResourceType, schedule, Project};
fn plan(name: &str) -> Project {
    let mut p = Project::new(chrono::NaiveDate::from_ymd_opt(2026, 1, 5).unwrap());
    p.title = name.into();
    let a = p.append_task("Design");
    let b = p.append_task("Build");
    let r = p.add_resource("Alice", ResourceType::Work);
    p.assign(a, p.resources[r].uid, 1.0).unwrap();
    p.link_tasks(&[a, b]).unwrap();
    schedule(&mut p);
    p
}
#[test]
fn master_pool_and_cross_project_links_survive_save() {
    let mut p = plan("Master");
    let source = plan("Phase 2");
    let root = p.insert_project(&source).unwrap();
    schedule(&mut p);
    assert_eq!(p.resources.len(), 1);
    assert!(p.calc.resources[0].overallocated);
    assert_eq!(
        p.tasks[root + 2].predecessors[0].pred,
        p.tasks[root + 1].uid
    );
    p.link_tasks(&[1, root + 1]).unwrap();
    let p = projectfcg::io::from_json(&projectfcg::io::to_json(&p).unwrap()).unwrap();
    assert!(!p.calc.resources[0].overallocated);
    assert!(p.tasks[root + 1].calc.start >= p.tasks[1].calc.finish);
    assert_eq!(p.tasks[root + 2].calc.finish, p.calc.finish);
}
#[test]
fn pool_update_and_revision_report() {
    let a = plan("Earlier");
    let mut b = a.clone();
    let mut pool = a.clone();
    pool.resources[0].std_rate = 10.;
    b.share_resources(&pool, true).unwrap();
    b.tasks[0].name = "New design".into();
    b.append_task("Deploy");
    schedule(&mut b);
    let report = b.compare_project(&a);
    assert!(report.contains("New design") && report.contains("Deploy") && report.contains("Cost"));
    assert_eq!(b.calc.total_cost, 80.);
}
#[test]
fn rejected_mpp_leaves_document_alone() {
    let mut app = projectfcg::app::ProjectFcgApp::new(plan("Keep"));
    app.open_bytes("bad.mpp".into(), vec![0; 40]);
    assert_eq!(app.project.title, "Keep");
    assert!(app.dialogs.message.is_some());
}
#[test]
fn optional_mpp_fixture() {
    if let Some(path) = std::env::var_os("PROJECTFCG_MPP_FIXTURE") {
        let (p, report) = projectfcg::mpp::read(&std::fs::read(path).unwrap()).unwrap();
        println!(
            "{} links, {}",
            p.tasks.iter().map(|t| t.predecessors.len()).sum::<usize>(),
            report
        );
        assert!(!p.tasks.is_empty());
        assert!(p.calc.finish.is_some());
    }
}

#[test]
fn multiple_subprojects_remain_siblings_with_a_single_shared_pool() {
    let mut p = plan("Master");
    let a = p.insert_project(&plan("First")).unwrap();
    let b = p.insert_project(&plan("Second")).unwrap();
    schedule(&mut p);
    assert_eq!(p.parent_of(a), None);
    assert_eq!(p.parent_of(b), None);
    assert_eq!(p.parent_of(b + 1), Some(b));
    assert_eq!(p.resources.len(), 1);
    assert_eq!(
        p.tasks
            .iter()
            .map(|t| t.uid)
            .collect::<std::collections::HashSet<_>>()
            .len(),
        p.tasks.len()
    );
}

#[test]
fn conflicting_resource_types_do_not_partly_merge_a_plan() {
    let mut master = plan("Before");
    let before = master.clone();
    let mut source = plan("Second");
    source.resources[0].rtype = ResourceType::Material;
    assert!(master.insert_project(&source).is_err());
    assert_eq!(master, before);
}

#[test]
fn optional_mpp_inherited_resource_hours() {
    let Some(path) = std::env::var_os("PROJECTFCG_MPP_RESOURCE_FIXTURE") else {
        return;
    };
    let bytes = std::fs::read(path).unwrap();
    let source = mpp_reader::read(&bytes).unwrap().project;
    let (imported, _) = projectfcg::mpp::read(&bytes).unwrap();
    let mut inherited = 0;
    for r in source.resources.iter().filter(|r| r.id.0 > 0) {
        let Some(cal) = r.calendar.and_then(|id| source.calendar(id)) else {
            continue;
        };
        let ri = imported.resource_index(r.id.0 as u32).unwrap();
        let effective = imported.resources[ri].effective_calendar(&imported.calendar);
        for d in cal.week.iter().filter(|d| d.inherited && d.working) {
            let minutes: i64 = d
                .periods
                .iter()
                .map(|p| p.duration.as_minutes().round() as i64)
                .sum();
            let actual: i64 = effective.week[(d.weekday as usize + 6) % 7]
                .iter()
                .map(|s| s.minutes())
                .sum();
            assert_eq!(minutes, actual);
            assert!(actual > 0);
            inherited += 1;
        }
    }
    println!("Checked {inherited} inherited working days");
    assert!(inherited > 0);
}

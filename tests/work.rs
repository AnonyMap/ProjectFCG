use chrono::{NaiveDate, NaiveDateTime};
use projectfcg::{model::ResourceType, ops::Field, schedule, work::Contour, Project};
fn at(day: u32, h: u32) -> NaiveDateTime {
    NaiveDate::from_ymd_opt(2026, 1, day)
        .unwrap()
        .and_hms_opt(h, 0, 0)
        .unwrap()
}
fn build() -> Project {
    let mut p = Project::new(at(5, 8).date());
    let i = p.append_task("Design");
    p.set_field_text(i, Field::Duration, "4d").unwrap();
    let r = p.add_resource("Ada", ResourceType::Work);
    p.resources[r].std_rate = 50.;
    p.resources[r].ovt_rate = 100.;
    p.assign(i, p.resources[r].uid, 1.).unwrap();
    schedule(&mut p);
    p
}

#[test]
fn splits_pause_usage_and_progress_but_keep_work_and_links() {
    let mut p = build();
    p.set_pauses(0, "1d + 1d, 2d + 1d").unwrap();
    let j = p.append_task("Test");
    p.link_tasks(&[0, j]).unwrap();
    schedule(&mut p);
    assert_eq!(p.tasks[0].calc.finish, Some(at(12, 17)));
    assert_eq!(p.tasks[j].calc.start, Some(at(13, 8)));
    assert_eq!(p.scheduled_percent(0, at(6, 17)), 25.);
    assert_eq!(p.assignment_work_between(0, at(6, 8), at(6, 17)), 0.);
    assert_eq!(p.assignment_work_between(0, at(5, 8), at(13, 8)), 1920.);
    p.set_baseline(None);
    assert_eq!(p.earned_value_at(at(6, 17))[0].bcws, 400.);
    let q = projectfcg::mspdi::from_xml(&projectfcg::mspdi::to_xml(&p))
        .unwrap()
        .0;
    assert_eq!(p.tasks[0].pauses, q.tasks[0].pauses);
    assert_eq!(q.tasks[0].calc.finish, p.tasks[0].calc.finish);
    p.set_pauses(0, "").unwrap();
    schedule(&mut p);
    assert_eq!(p.earned_value_at(at(6, 17))[0].bcws, 400.);
}
#[test]
fn a_second_assignment_can_fill_the_gap_without_leveling() {
    let mut p = build();
    p.set_pauses(0, "1d + 1d").unwrap();
    let j = p.append_task("Other");
    p.set_start(j, at(6, 8)).unwrap();
    p.assign(j, p.resources[0].uid, 1.).unwrap();
    schedule(&mut p);
    assert!(!p.calc.resources[0].overallocated);
    projectfcg::leveling::level(&mut p, None);
    assert_eq!(p.tasks[j].calc.start, Some(at(6, 8)));
}
#[test]
fn work_contours_conserve_minutes_and_overtime_reprices_work() {
    let mut p = build();
    p.assignments[0].overtime = 120;
    for curve in Contour::ALL {
        p.assignments[0].contour = curve;
        schedule(&mut p);
        assert_eq!(p.calc.total_cost, 1700.);
        let early = p.assignment_work_between(0, at(5, 8), at(6, 17));
        let late = p.assignment_work_between(0, at(7, 8), at(8, 17));
        assert!((early + late - 1920.).abs() < 1e-5);
        if curve == Contour::FrontLoaded {
            assert!(early > late);
        }
        if curve == Contour::BackLoaded {
            assert!(early < late);
        }
        let q = projectfcg::mspdi::from_xml(&projectfcg::mspdi::to_xml(&p))
            .unwrap()
            .0;
        assert_eq!(q.assignments, p.assignments);
    }
}

#[test]
fn shortening_work_does_not_restore_old_overtime_on_extension() {
    let mut p = build();
    p.assignments[0].overtime = 600;
    p.set_field_text(0, Field::Duration, "1d").unwrap();
    assert_eq!(p.assignments[0].overtime, 480);
    p.set_assignment_work(0, 60).unwrap();
    p.set_assignment_work(0, 960).unwrap();
    assert_eq!(p.assignments[0].overtime, 60);
    schedule(&mut p);
    assert_eq!(p.calc.total_cost, 850.);
}

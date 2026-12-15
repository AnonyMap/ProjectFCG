use projectfcg::app::sample;
use projectfcg::reports;

#[test]
fn quality_finds_missing_actual_start_by_row() {
    let p = sample::software_release();
    let findings = reports::quality(&p);
    assert!(findings
        .iter()
        .any(|(row, text)| *row == 2 && text.contains("actual start")));
}

#[test]
fn reports_include_scheduled_dates_costs_and_actionable_sections() {
    let p = sample::software_release();
    let cash = reports::cash_flow(&p);
    assert!(cash.contains("Cash-flow forecast — Software Release 2.0"));
    assert!(cash.contains("2026-11"));
    assert!(cash.contains("Total"));
    assert!(cash.contains("$"));
    assert!(cash.contains(&format!(
        "Total        {}",
        projectfcg::resources::fmt_money(p.calc.total_cost, &p.settings.currency_symbol)
    )));

    let capacity = reports::capacity(&p);
    assert!(capacity.contains("Resource capacity forecast"));
    assert!(capacity.contains("Marco Ruiz"));
    assert!(capacity.contains("peak"));
    assert!(capacity.contains("allocated") && capacity.contains("available"));

    let portfolio = reports::portfolio(&p);
    assert!(portfolio.contains("Planning"));
    assert!(portfolio.contains("Project finish:"));
    assert!(portfolio.contains("$"));

    let executive = reports::executive(&p);
    assert!(executive.contains("Executive report"));
    assert!(executive.contains("Priority actions"));
    assert!(executive.contains("Forecast finish:"));
}

#[test]
fn empty_project_reports_are_useful_and_bounded() {
    let p = projectfcg::Project::new(chrono::NaiveDate::from_ymd_opt(2026, 1, 1).unwrap());
    assert!(reports::cash_flow(&p).contains("No active scheduled work"));
    assert!(reports::capacity(&p).contains("No scheduled work-resource assignments"));
    assert!(reports::portfolio(&p).contains("No top-level tasks"));
    assert!(reports::executive(&p).contains("0/0 tasks complete"));
}

#[test]
fn reports_use_the_projects_currency_symbol() {
    let mut p = sample::software_release();
    p.settings.currency_symbol = "€".into();
    let cash = reports::cash_flow(&p);
    let portfolio = reports::portfolio(&p);
    assert!(cash.contains('€'));
    assert!(portfolio.contains('€'));
    assert!(!cash.contains('$'));
}

#[test]
fn inactive_phases_are_excluded_from_every_rollup() {
    let mut p = sample::software_release();
    for t in &mut p.tasks {
        if t.outline_level == 1 {
            t.active = false;
        }
    }
    projectfcg::schedule(&mut p);
    assert!(reports::portfolio(&p).contains("No top-level tasks"));
    assert!(reports::executive(&p).contains("0/0 tasks complete"));
    assert!(reports::cash_flow(&p).contains("No active scheduled work"));
    assert!(reports::capacity(&p).contains("No scheduled work-resource assignments"));
    assert!(reports::quality(&p).is_empty());
}

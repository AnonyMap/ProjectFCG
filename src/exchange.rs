//! Task-table workbooks, floating local calendar events and vector milestone slides.
use crate::{
    duration::{DurUnit, Duration, DurationSettings, Lag},
    ops::Field,
    schedule, Project,
};
use chrono::NaiveDate;
use std::io::{Cursor, Read, Write};
use zip::{write::SimpleFileOptions, ZipArchive, ZipWriter};

fn xml(s: &str) -> String {
    s.chars()
        .filter(|c| !c.is_control() || matches!(c, '\t' | '\r' | '\n'))
        .collect::<String>()
        .replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}

// The screen rounds to two decimal places. Use exact minutes when the
// displayed value would change the scheduled duration on import.
fn duration_text(duration: Duration, settings: &DurationSettings) -> String {
    let text = duration.format(settings);
    if Duration::parse(&text, settings, DurUnit::Day) == Ok(duration) {
        text
    } else {
        Duration {
            unit: DurUnit::Minute,
            ..duration
        }
        .format(settings)
    }
}

fn lag_text(lag: Lag, settings: &DurationSettings) -> String {
    match lag {
        Lag::Percent(p) if p != 0. => format!("{p:+}%"),
        Lag::Time {
            minutes,
            unit,
            elapsed,
        } if minutes != 0 => {
            let d = Duration {
                minutes: minutes.abs(),
                unit,
                elapsed,
                estimated: false,
            };
            format!(
                "{}{}",
                if minutes < 0 { "-" } else { "+" },
                duration_text(d, settings)
            )
        }
        _ => String::new(),
    }
}

pub fn workbook(p: &Project) -> Result<Vec<u8>, String> {
    let mut archive = ZipWriter::new(Cursor::new(Vec::new()));
    let mut part = |path: &str, s: &str| -> Result<(), String> {
        archive
            .start_file(path, SimpleFileOptions::default())
            .map_err(|e| e.to_string())?;
        archive.write_all(s.as_bytes()).map_err(|e| e.to_string())
    };
    part(
        "[Content_Types].xml",
        r#"<Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types"><Default Extension="rels" ContentType="application/vnd.openxmlformats-package.relationships+xml"/><Override PartName="/xl/workbook.xml" ContentType="application/vnd.openxmlformats-officedocument.spreadsheetml.sheet.main+xml"/><Override PartName="/xl/worksheets/sheet1.xml" ContentType="application/vnd.openxmlformats-officedocument.spreadsheetml.worksheet+xml"/></Types>"#,
    )?;
    part(
        "_rels/.rels",
        r#"<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/officeDocument" Target="xl/workbook.xml"/></Relationships>"#,
    )?;
    part(
        "xl/workbook.xml",
        r#"<workbook xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships"><sheets><sheet name="Tasks" sheetId="1" r:id="rId1"/></sheets></workbook>"#,
    )?;
    part(
        "xl/_rels/workbook.xml.rels",
        r#"<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/worksheet" Target="worksheets/sheet1.xml"/></Relationships>"#,
    )?;
    let mut sheet = String::from(
        r#"<worksheet xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main"><sheetViews><sheetView workbookViewId="0"><pane ySplit="1" topLeftCell="A2" state="frozen"/></sheetView></sheetViews><cols><col min="1" max="1" width="8" customWidth="1"/><col min="2" max="2" width="40" customWidth="1"/><col min="3" max="16" width="22" customWidth="1"/></cols><sheetData>"#,
    );
    let mut row = |n: usize, values: Vec<String>| {
        sheet.push_str(&format!(r#"<row r="{n}">"#));
        for (i, v) in values.iter().enumerate() {
            let col = (b'A' + i as u8) as char;
            if n > 1 && matches!(i, 0 | 2 | 5 | 6 | 13..=15) {
                sheet.push_str(&format!(r#"<c r="{col}{n}"><v>{v}</v></c>"#));
            } else {
                sheet.push_str(&format!(
                    r#"<c r="{col}{n}" t="inlineStr"><is><t xml:space="preserve">{}</t></is></c>"#,
                    xml(&v)
                ));
            }
        }
        sheet.push_str("</row>");
    };
    row(
        1,
        [
            "ID",
            "Name",
            "Level",
            "Duration",
            "Predecessors",
            "% Complete",
            "Fixed Cost",
            "Notes",
            "Project Start",
            "Start",
            "Finish",
            "Mode",
            "Active",
            "Minutes Per Day",
            "Minutes Per Week",
            "Days Per Month",
        ]
        .map(String::from)
        .to_vec(),
    );
    for (i, t) in p.tasks.iter().enumerate() {
        let date = |d: Option<chrono::NaiveDateTime>| {
            d.map(|x| x.format("%Y-%m-%d %H:%M").to_string())
                .unwrap_or_default()
        };
        row(
            i + 2,
            vec![
                (i + 1).to_string(),
                t.name.clone(),
                t.outline_level.to_string(),
                duration_text(t.duration, &p.settings.durations),
                p.task_predecessors(i, |lag| lag_text(lag, &p.settings.durations))
                    .collect::<Vec<_>>()
                    .join(","),
                t.percent_complete.to_string(),
                t.fixed_cost.to_string(),
                t.notes.clone(),
                date(Some(p.start)),
                date(t.calc.start),
                date(t.calc.finish),
                format!("{:?}", t.mode),
                t.active.to_string(),
                p.settings.durations.minutes_per_day.to_string(),
                p.settings.durations.minutes_per_week.to_string(),
                p.settings.durations.days_per_month.to_string(),
            ],
        );
    }
    sheet.push_str("</sheetData></worksheet>");
    part("xl/worksheets/sheet1.xml", &sheet)?;
    Ok(archive.finish().map_err(|e| e.to_string())?.into_inner())
}

fn parse(s: &str) -> Result<roxmltree::Document<'_>, String> {
    roxmltree::Document::parse_with_options(
        s,
        roxmltree::ParsingOptions {
            nodes_limit: 1_000_000,
            ..Default::default()
        },
    )
    .map_err(|e| e.to_string())
}

fn workbook_date(
    value: &str,
    default: chrono::NaiveTime,
    mac_epoch: bool,
) -> Result<chrono::NaiveDateTime, String> {
    let Ok(serial) = value.parse::<f64>() else {
        return crate::model::parse_date(value, default);
    };
    if !(0.0..=110_000.0).contains(&serial) {
        return Err("Invalid Excel date".into());
    }
    // The 1900 system counts a fictitious leap day as day 60.
    let epoch = if mac_epoch {
        (1904, 1, 1)
    } else if serial < 60.0 {
        (1899, 12, 31)
    } else {
        (1899, 12, 30)
    };
    let day = NaiveDate::from_ymd_opt(epoch.0, epoch.1, epoch.2).unwrap()
        + chrono::Duration::days(serial.trunc() as i64);
    let dt = if serial.fract() == 0.0 {
        day.and_time(default)
    } else {
        day.and_hms_opt(0, 0, 0).unwrap()
            + chrono::Duration::seconds((serial.fract() * 86400.).round() as i64)
    };
    if dt.date() < crate::calendar::min_date() || dt.date() > crate::calendar::max_date() {
        return Err("Excel date outside supported range.".into());
    }
    Ok(dt)
}

pub fn read_workbook(bytes: &[u8]) -> Result<Project, String> {
    let mut zip = ZipArchive::new(Cursor::new(bytes)).map_err(|e| e.to_string())?;
    let shared = zip.file_names().any(|n| n == "xl/sharedStrings.xml");
    let mut part = |name: &str| -> Result<String, String> {
        let mut data = String::new();
        let limit = 32 * 1024 * 1024;
        zip.by_name(name)
            .map_err(|e| e.to_string())?
            .take(limit + 1)
            .read_to_string(&mut data)
            .map_err(|e| e.to_string())?;
        if data.len() as u64 > limit {
            return Err("Workbook section exceeds 32 MB.".into());
        }
        Ok(data)
    };
    let strings = |node: roxmltree::Node<'_, '_>| {
        node.descendants()
            .filter(|e| e.is_element() && e.tag_name().name() == "t")
            .filter_map(|e| e.text())
            .collect::<String>()
    };
    let pool = if shared {
        parse(&part("xl/sharedStrings.xml")?)?
            .descendants()
            .filter(|e| e.tag_name().name() == "si")
            .map(strings)
            .collect::<Vec<_>>()
    } else {
        vec![]
    };
    let book = part("xl/workbook.xml")?;
    let doc = parse(&book)?;
    let mac_epoch = doc.descendants().any(|n| {
        n.tag_name().name() == "workbookPr" && matches!(n.attribute("date1904"), Some("1" | "true"))
    });
    let id = doc
        .descendants()
        .find(|e| e.tag_name().name() == "sheet")
        .and_then(|e| e.attributes().find(|a| a.name() == "id"))
        .ok_or("Workbook has no sheets.")?
        .value();
    let rels = part("xl/_rels/workbook.xml.rels")?;
    let rel = parse(&rels)?;
    let target = rel
        .descendants()
        .find(|n| n.attribute("Id") == Some(id))
        .and_then(|n| n.attribute("Target"))
        .ok_or("Missing first worksheet.")?;
    let path = if target.starts_with('/') {
        target[1..].to_owned()
    } else {
        format!("xl/{target}")
    };
    let data = part(&path)?;
    let doc = parse(&data)?;
    let mut rows = vec![];
    let mut sheet_row = 0usize;
    let mut last_used = None;
    let mut budget = 32 * 1024 * 1024usize;
    for row in doc.descendants().filter(|n| n.tag_name().name() == "row") {
        sheet_row = match row.attribute("r") {
            Some(n) => n
                .parse::<usize>()
                .map_err(|_| "Invalid worksheet row number.")?,
            None => sheet_row.saturating_add(1),
        };
        let mut vals = vec![];
        for c in row.children().filter(|n| n.tag_name().name() == "c") {
            let col = if let Some(addr) = c.attribute("r") {
                addr.bytes()
                    .take_while(u8::is_ascii_uppercase)
                    .fold(0usize, |n, b| {
                        n.saturating_mul(26).saturating_add((b - b'A' + 1) as usize)
                    })
                    .saturating_sub(1)
            } else {
                vals.len()
            };
            if col >= 128 {
                continue;
            }
            let raw = c
                .children()
                .find(|n| n.tag_name().name() == "v")
                .and_then(|n| n.text())
                .unwrap_or_default();
            let val = match c.attribute("t") {
                Some("s") => pool
                    .get(
                        raw.parse::<usize>()
                            .map_err(|_| "Invalid shared string index")?,
                    )
                    .ok_or("Missing shared string")?
                    .as_str(),
                Some("inlineStr") => &strings(c),
                _ => raw,
            };
            budget = budget
                .checked_sub(val.len() + 24 * (col + 1).saturating_sub(vals.len()))
                .ok_or("Workbook task table is too large.")?;
            if vals.len() <= col {
                vals.resize(col + 1, String::new())
            }
            vals[col] = val.to_owned();
        }
        if vals.iter().any(|v| !v.trim().is_empty()) {
            if last_used.is_some_and(|n: usize| n.checked_add(1) != Some(sheet_row)) {
                return Err(format!("Check the gap or row order before worksheet row {sheet_row}. Keep task rows consecutive so predecessor numbers stay valid."));
            }
            last_used = Some(sheet_row);
            rows.push(vals)
        }
    }
    let (head, rows) = rows.split_first().ok_or("Empty worksheet.")?;
    let get = |r: usize, name: &str| {
        head.iter()
            .position(|h| h.trim().eq_ignore_ascii_case(name))
            .and_then(|i| rows.get(r)?.get(i))
            .map(String::as_str)
            .unwrap_or("")
    };
    let has_name = head.iter().any(|h| {
        h.trim().eq_ignore_ascii_case("Name") || h.trim().eq_ignore_ascii_case("Task Name")
    });
    if rows.is_empty() || !has_name {
        return Err(
            "Use a Name or Task Name column on the first sheet and at least one task.".into(),
        );
    }
    let mut p = Project::new(chrono::Local::now().date_naive());
    p.calendar_id = crate::io::imported_calendar_id(bytes);
    // Older and third-party sheets can omit these project-wide settings.
    let factor = |name: &str, default: i64, min: i64, max: i64| -> Result<i64, String> {
        let mut setting = None;
        for i in 0..rows.len() {
            let raw = get(i, name).trim();
            if raw.is_empty() {
                continue;
            }
            let value = raw
                .parse::<i64>()
                .ok()
                .filter(|v| (min..=max).contains(v))
                .ok_or_else(|| {
                    format!("Task {} — {name} must be between {min} and {max}.", i + 1)
                })?;
            if setting
                .replace(value)
                .is_some_and(|previous| previous != value)
            {
                return Err(format!(
                    "Task {} — {name} must be the same for the whole project.",
                    i + 1
                ));
            }
        }
        Ok(setting.unwrap_or(default))
    };
    let settings = &mut p.settings.durations;
    settings.minutes_per_day = factor("Minutes Per Day", settings.minutes_per_day, 1, 1440)?;
    settings.minutes_per_week = factor(
        "Minutes Per Week",
        settings.minutes_per_week,
        settings.minutes_per_day,
        10080,
    )?;
    settings.days_per_month = factor("Days Per Month", settings.days_per_month, 1, 31)?;
    let start = get(0, "Project Start");
    if !start.is_empty() {
        p.start = workbook_date(start, p.default_start_time(), mac_epoch)?;
    }
    for i in 0..rows.len() {
        let id = get(i, "ID").trim();
        if !id.is_empty() && id.parse::<usize>().ok() != Some(i + 1) {
            return Err(format!(
                "Expected task ID {}. Check row order and predecessor numbers.",
                i + 1
            ));
        }
        let name = if get(i, "Name").is_empty() {
            get(i, "Task Name")
        } else {
            get(i, "Name")
        };
        let err = |e: &str| format!("Task {} ({name}) — {e}", i + 1);
        let level = get(i, "Level");
        let depth = if level.is_empty() {
            1
        } else {
            level
                .parse::<u32>()
                .map_err(|_| err("Invalid outline level"))?
        };
        if depth == 0 || depth > p.tasks.last().map_or(1, |t| t.outline_level + 1) || depth > 100 {
            return Err(err("Invalid outline level"));
        }
        p.append_task(name);
        let t = &mut p.tasks[i];
        t.outline_level = depth;
        t.notes = get(i, "Notes").to_string();
        t.active = !matches!(
            get(i, "Active").to_lowercase().as_str(),
            "false" | "no" | "0"
        );
        if !get(i, "Fixed Cost").is_empty() {
            t.fixed_cost =
                crate::resources::parse_money(get(i, "Fixed Cost"), "$").map_err(|e| err(&e))?;
        }
        if !get(i, "Duration").is_empty() {
            p.set_field_text(i, Field::Duration, get(i, "Duration"))
                .map_err(|e| err(&e))?
        }
        if get(i, "Mode").to_lowercase().starts_with("manual") {
            p.set_mode(i, crate::model::TaskMode::Manual);
        }
        if !get(i, "Start").is_empty()
            && (get(i, "Mode").is_empty() || p.tasks[i].mode == crate::model::TaskMode::Manual)
        {
            let v = get(i, "Start");
            let dt = workbook_date(v, p.default_start_time(), mac_epoch).map_err(|e| err(&e))?;
            p.set_start(i, dt)?;
        }
    }
    for i in 0..rows.len() {
        if !get(i, "Predecessors").trim().is_empty() {
            p.set_predecessors_text(i, get(i, "Predecessors"))
                .map_err(|e| format!("Task {} — {e}", i + 1))?
        }
    }
    p.sanitize();
    schedule(&mut p);
    // Progress records actual dates. Derive them only after predecessors,
    // calendars and summary rollups have been calculated.
    for i in 0..rows.len() {
        let progress = get(i, "% Complete").trim();
        if !progress.is_empty() && !p.tasks[i].calc.is_summary {
            p.set_field_text(i, Field::PercentComplete, progress)
                .map_err(|e| format!("Task {} — {e}", i + 1))?;
        }
    }
    schedule(&mut p);
    Ok(p)
}

fn line(out: &mut String, s: &str) {
    let mut count = 0;
    for ch in s.chars() {
        if count + ch.len_utf8() > 75 {
            out.push_str("\r\n ");
            count = 1
        }
        out.push(ch);
        count += ch.len_utf8();
    }
    out.push_str("\r\n")
}
pub fn calendar(p: &Project) -> String {
    let mut out=String::from("BEGIN:VCALENDAR\r\nVERSION:2.0\r\nPRODID:-//ProjectFCG//Tasks//EN\r\nCALSCALE:GREGORIAN\r\n");
    let inactive = p.inactive_mask();
    let stamp = chrono::Utc::now().format("%Y%m%dT%H%M%SZ").to_string();
    let escape = |s: &str| {
        s.replace('\\', "\\\\")
            .replace(';', "\\;")
            .replace(',', "\\,")
            .replace("\r\n", "\n")
            .replace(['\r', '\n'], "\\n")
    };
    let key = p.calendar_id;
    for (i, t) in p.tasks.iter().enumerate() {
        if inactive[i] || t.calc.is_summary {
            continue;
        }
        for (segment, (start, end, _)) in p.bar_segments(i).into_iter().enumerate() {
            let suffix = if segment == 0 {
                String::new()
            } else {
                format!("-{segment}")
            };
            line(&mut out, "BEGIN:VEVENT");
            line(
                &mut out,
                &format!("UID:{key:x}-{}{suffix}@projectfcg", t.uid),
            );
            line(&mut out, &format!("DTSTAMP:{stamp}"));
            line(
                &mut out,
                &format!("DTSTART:{}", start.format("%Y%m%dT%H%M%S")),
            );
            if end > start {
                line(&mut out, &format!("DTEND:{}", end.format("%Y%m%dT%H%M%S")));
            }
            line(&mut out, &format!("SUMMARY:{}", escape(&t.name)));
            if !t.notes.is_empty() {
                line(&mut out, &format!("DESCRIPTION:{}", escape(&t.notes)))
            }
            line(&mut out, "TRANSP:TRANSPARENT");
            line(&mut out, "END:VEVENT");
        }
    }
    line(&mut out, "END:VCALENDAR");
    out
}

pub fn timeline(p: &Project) -> Result<String, String> {
    use std::fmt::Write;
    let inactive = p.inactive_mask();
    let mut rows: Vec<_> = p
        .tasks
        .iter()
        .enumerate()
        .filter(|(i, t)| {
            !inactive[*i]
                && !t.calc.is_summary
                && (t.duration.minutes == 0 || t.milestone || t.on_timeline)
        })
        .filter_map(|(_, t)| Some((t.calc.start?, t.calc.finish?, t)))
        .collect();
    rows.sort_by_key(|r| r.1);
    let start = rows
        .iter()
        .map(|r| r.0)
        .min()
        .ok_or("Add a milestone or mark a task for the timeline.")?;
    let end = rows.last().unwrap().1;
    let h = 158 + rows.len() * 55;
    let scale = |d: chrono::NaiveDateTime| {
        500. + (d - start).num_minutes() as f64 * 616. / (end - start).num_minutes().max(1) as f64
    };
    let mut out = format!(
        r##"<svg xmlns="http://www.w3.org/2000/svg" width="1200" height="{h}" viewBox="0 0 1200 {h}" font-family="sans-serif" fill="#183553"><rect width="100%" height="100%" fill="white"/><text x="42" y="51" font-size="30" font-weight="bold">{}</text><text x="42" y="90" font-size="17">MILESTONES AND KEY TASKS</text><text x="500" y="90">{} </text><text x="1120" y="90" text-anchor="end">{}</text>"##,
        xml(&p.title),
        start.date(),
        end.date()
    );
    for (i, (a, b, t)) in rows.into_iter().enumerate() {
        let y = 142 + i * 55;
        let x = scale(b);
        let left = scale(a);
        let color = if t.percent_complete >= 100. {
            "#137865"
        } else {
            "#225eca"
        };
        let name = if t.name.chars().count() > 29 {
            format!("{}…", t.name.chars().take(28).collect::<String>())
        } else {
            t.name.clone()
        };
        write!(out,r##"<g transform="translate(0 {y})"><title>{}</title><path d="M500 0 H1120" stroke="#d7e1ef" stroke-width="3"/><text x="42" y="6" font-size="17">{}</text><text x="465" y="6" text-anchor="end">{}</text><path d="M{left} 0 H{x}" stroke="{color}" stroke-width="7"/><path transform="translate({x} 0)" d="M0 -10 L10 0 0 10 -10 0Z" fill="{color}"/></g>"##,xml(&t.name),xml(&name),b.date()).unwrap();
    }
    out.push_str("</svg>");
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn excel_epochs_times_and_bounds() {
        let time = chrono::NaiveTime::from_hms_opt(8, 0, 0).unwrap();
        let noon = NaiveDate::from_ymd_opt(1904, 1, 1)
            .unwrap()
            .and_hms_opt(12, 0, 0)
            .unwrap();
        assert_eq!(workbook_date("1462.5", time, false).unwrap(), noon);
        assert_eq!(workbook_date("0.5", time, true).unwrap(), noon);
        assert_eq!(workbook_date("1462", time, false).unwrap().time(), time);
        for bad in ["NaN", "100000000000", "-1"] {
            assert!(workbook_date(bad, time, false).is_err());
        }
    }
}

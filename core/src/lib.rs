//! Turns tachoparser JSON output of driver card downloads into merged per-driver history.

use serde::Serialize;
use serde_json::Value;
use std::collections::BTreeMap;

pub mod compare;
pub mod rules;
pub mod vehicle;

#[derive(Serialize, Clone, Debug, PartialEq)]
pub struct Segment {
    pub start_min: u16,
    pub end_min: u16,
    /// "rest" | "availability" | "work" | "driving"
    pub activity: &'static str,
    pub card_present: bool,
    pub team: bool,
}

#[derive(Serialize, Clone, Debug)]
pub struct Day {
    /// YYYY-MM-DD, UTC
    pub date: String,
    pub distance_km: u32,
    pub segments: Vec<Segment>,
}

#[derive(Serialize, Clone, Debug)]
pub struct VehicleUse {
    pub registration: String,
    pub first_use: String,
    pub last_use: String,
    pub odometer_begin: u64,
    pub odometer_end: u64,
}

#[derive(Serialize, Clone, Debug, Default)]
pub struct Driver {
    pub card_number: String,
    pub surname: String,
    pub first_names: String,
    pub card_expiry: String,
    pub days: Vec<Day>,
    pub vehicles: Vec<VehicleUse>,
    pub files: Vec<String>,
    pub violations: Vec<rules::Violation>,
    /// Approximate time of the newest download: ISO time or YYYY-MM-DD (UTC).
    pub last_download: String,
    /// Dates not covered by any download (between the oldest and the newest file).
    pub gaps: Vec<Gap>,
    pub places: Vec<Place>,
    /// Ferry / train and out-of-scope entries from the card.
    pub conditions: Vec<rules::Condition>,
    pub comparisons: Vec<compare::Comparison>,
    /// (first, last) date of each download, used to find `gaps`.
    #[serde(skip)]
    pub ranges: Vec<(String, String)>,
}

/// Begin or end of a daily work period as entered on the card.
#[derive(Serialize, Clone, Debug)]
pub struct Place {
    pub time: String,
    /// true = begin of the work period, false = end
    pub begin: bool,
    /// NationNumeric code (Annex 1B), e.g. 12 = CZ
    pub country: u64,
    pub odometer: u64,
}

/// Inclusive range of dates (YYYY-MM-DD) missing between downloads.
#[derive(Serialize, Clone, Debug, PartialEq)]
pub struct Gap {
    pub from: String,
    pub to: String,
}

fn date_of_index(i: i64) -> String {
    let (y, m, d) = rules::civil_from_days(i);
    format!("{y:04}-{m:02}-{d:02}")
}

/// Dates that no download covers, given each download's (first, last) date.
pub fn coverage_gaps(ranges: &[(String, String)]) -> Vec<Gap> {
    let mut r: Vec<(i64, i64)> = ranges
        .iter()
        .filter_map(|(a, b)| Some((rules::day_index(a)?, rules::day_index(b)?)))
        .collect();
    r.sort();
    let mut gaps = Vec::new();
    let mut covered_to: Option<i64> = None;
    for (a, b) in r {
        if let Some(end) = covered_to {
            if a > end + 1 {
                gaps.push(Gap { from: date_of_index(end + 1), to: date_of_index(a - 1) });
            }
        }
        covered_to = Some(covered_to.map_or(b, |e| e.max(b)));
    }
    gaps
}

pub(crate) fn range_of<'a>(dates: impl Iterator<Item = &'a String>) -> Vec<(String, String)> {
    let v: Vec<&String> = dates.collect();
    match (v.iter().min(), v.iter().max()) {
        (Some(a), Some(b)) => vec![((*a).clone(), (*b).clone())],
        _ => vec![],
    }
}

/// One parsed card download.
#[derive(Debug)]
pub struct CardDownload {
    pub file: String,
    pub driver: Driver,
}

/// Vehicle unit downloads start with the TREP prefix 0x76; card downloads start with an EF tag.
pub fn is_vehicle_file(bytes: &[u8]) -> bool {
    bytes.first() == Some(&0x76)
}

pub(crate) fn s(v: &Value, path: &[&str]) -> String {
    let mut cur = v;
    for p in path {
        cur = &cur[*p];
    }
    cur.as_str().unwrap_or("").trim().to_string()
}

fn activity_name(work_type: u64) -> &'static str {
    match work_type {
        0 => "rest",
        1 => "availability",
        2 => "work",
        _ => "driving",
    }
}

/// Builds day segments from activity change entries (each entry starts an activity at `minutes`).
pub fn segments(changes: &[Value]) -> Vec<Segment> {
    let mut out: Vec<Segment> = Vec::new();
    for (i, c) in changes.iter().enumerate() {
        let start = c["minutes"].as_u64().unwrap_or(0).min(1440) as u16;
        let end = changes
            .get(i + 1)
            .and_then(|n| n["minutes"].as_u64())
            .unwrap_or(1440)
            .min(1440) as u16;
        if end <= start {
            continue;
        }
        let seg = Segment {
            start_min: start,
            end_min: end,
            activity: activity_name(c["work_type"].as_u64().unwrap_or(0)),
            card_present: c["card_present"].as_bool().unwrap_or(false),
            team: c["team"].as_bool().unwrap_or(false),
        };
        // join neighbours with the same state so the timeline stays readable
        if let Some(last) = out.last_mut() {
            if last.end_min == seg.start_min
                && last.activity == seg.activity
                && last.card_present == seg.card_present
                && last.team == seg.team
            {
                last.end_min = seg.end_min;
                continue;
            }
        }
        out.push(seg);
    }
    out
}

/// Reads tachoparser `-card` JSON. Returns None when the file holds no driver identification.
pub fn parse_card(file: &str, v: &Value) -> Option<CardDownload> {
    let id = &v["card_identification_and_driver_card_holder_identification_1"];
    let card_number = s(id, &["card_identification", "card_number"]);
    if card_number.is_empty() {
        return None;
    }
    // Gen1 application holds the same days as Gen2 and tachoparser decodes it reliably.
    let days: Vec<Day> = v["card_driver_activity_1"]["decoded_activity_daily_records"]
        .as_array()
        .map(|a| a.as_slice())
        .unwrap_or(&[])
        .iter()
        .filter_map(|r| {
            let date = r["activity_record_date"].as_str()?.get(..10)?.to_string();
            if date.starts_with("1970") {
                return None;
            }
            let changes = r["activity_change_info"].as_array()?;
            Some(Day {
                date,
                distance_km: r["activity_day_distance"].as_u64().unwrap_or(0) as u32,
                segments: segments(changes),
            })
        })
        .collect();
    let vehicles = v["card_vehicles_used_1"]["card_vehicle_records"]
        .as_array()
        .map(|a| a.as_slice())
        .unwrap_or(&[])
        .iter()
        .filter(|r| {
            let first = r["vehicle_first_use"].as_str().unwrap_or("");
            !first.is_empty() && !first.starts_with("1970")
        })
        .map(|r| VehicleUse {
            registration: s(r, &["vehicle_registration", "vehicle_registration_number"]),
            first_use: s(r, &["vehicle_first_use"]),
            last_use: s(r, &["vehicle_last_use"]),
            odometer_begin: r["vehicle_odometer_begin"].as_u64().unwrap_or(0),
            odometer_end: r["vehicle_odometer_end"].as_u64().unwrap_or(0),
        })
        .collect();
    let places = v["card_place_daily_work_period_1"]["place_records"]
        .as_array()
        .map(|a| a.as_slice())
        .unwrap_or(&[])
        .iter()
        .filter_map(|r| {
            let time = r["entry_time"].as_str()?.to_string();
            (!time.starts_with("1970")).then(|| Place {
                time,
                begin: r["entry_type_daily_work_period"].as_u64() == Some(0),
                country: r["daily_work_period_country"].as_u64().unwrap_or(0),
                odometer: r["vehicle_odometer_value"].as_u64().unwrap_or(0),
            })
        })
        .collect();
    let conditions = v["specific_conditions_1"]["specific_condition_records"]
        .as_array()
        .map(|a| a.as_slice())
        .unwrap_or(&[])
        .iter()
        .filter_map(|r| {
            let time = r["entry_time"].as_str().filter(|t| !t.starts_with("1970"))?.to_string();
            let kind = r["specific_condition_type"].as_u64().filter(|&k| (1..=4).contains(&k))? as u8;
            Some(rules::Condition { time, kind })
        })
        .collect();
    let ranges = range_of(days.iter().map(|d| &d.date));
    Some(CardDownload {
        file: file.to_string(),
        driver: Driver {
            card_number,
            surname: s(id, &["driver_card_holder_identification", "card_holder_name", "holder_surname"]),
            first_names: s(id, &["driver_card_holder_identification", "card_holder_name", "holder_first_names"]),
            card_expiry: s(id, &["card_identification", "card_expiry_date"]),
            days,
            vehicles,
            files: vec![file.to_string()],
            violations: Vec::new(),
            last_download: s(&v["last_card_download_1"], &["last_card_download"]),
            gaps: Vec::new(),
            places,
            conditions,
            comparisons: Vec::new(),
            ranges,
        },
    })
}

fn newest_day(d: &CardDownload) -> String {
    d.driver.days.iter().map(|x| x.date.clone()).max().unwrap_or_default()
}

/// Merges overlapping downloads per card number. For a date present in several files the
/// newest download wins, because the last day of an older download is usually unfinished.
pub fn merge(mut downloads: Vec<CardDownload>) -> Vec<Driver> {
    downloads.sort_by_key(newest_day);
    #[allow(clippy::type_complexity)]
    let mut by_card: BTreeMap<String, (Driver, BTreeMap<String, Day>, BTreeMap<String, VehicleUse>, BTreeMap<String, Place>, BTreeMap<String, rules::Condition>)> =
        BTreeMap::new();
    for d in downloads {
        let entry = by_card
            .entry(d.driver.card_number.clone())
            .or_insert_with(|| (d.driver.clone(), BTreeMap::new(), BTreeMap::new(), BTreeMap::new(), BTreeMap::new()));
        entry.0.surname = d.driver.surname.clone();
        entry.0.first_names = d.driver.first_names.clone();
        entry.0.card_expiry = d.driver.card_expiry.clone();
        if !entry.0.files.contains(&d.file) {
            entry.0.files.push(d.file.clone());
            entry.0.ranges.extend(d.driver.ranges.iter().cloned());
        }
        entry.0.last_download = entry.0.last_download.clone().max(d.driver.last_download.clone());
        for p in d.driver.places {
            entry.3.insert(format!("{}|{}", p.time, p.begin), p);
        }
        for c in d.driver.conditions {
            entry.4.insert(format!("{}|{}", c.time, c.kind), c);
        }
        for day in d.driver.days {
            entry.1.insert(day.date.clone(), day);
        }
        for v in d.driver.vehicles {
            entry.2.insert(format!("{}|{}", v.first_use, v.registration), v);
        }
    }
    by_card
        .into_values()
        .map(|(mut drv, days, vehicles, places, conditions)| {
            drv.days = days.into_values().collect();
            drv.places = places.into_values().rev().collect();
            drv.gaps = coverage_gaps(&drv.ranges);
            // the card stores the previous download time, so the newest recorded day is the better lower bound
            if let Some(last) = drv.days.last() {
                drv.last_download = drv.last_download.clone().max(last.date.clone());
            }
            drv.vehicles = vehicles.into_values().rev().collect();
            drv.conditions = conditions.into_values().collect();
            drv.violations = rules::check_with(&drv.days, &drv.conditions);
            drv
        })
        .collect()
}

/// Result of loading a folder: merged drivers plus files that could not be read.
#[derive(Serialize, Debug)]
pub struct FolderData {
    pub drivers: Vec<Driver>,
    pub vehicles: Vec<vehicle::Vehicle>,
    pub errors: Vec<String>,
}

fn collect_ddd(dir: &std::path::Path, out: &mut Vec<std::path::PathBuf>) {
    let Ok(rd) = std::fs::read_dir(dir) else { return };
    for e in rd.flatten() {
        let p = e.path();
        if p.is_dir() {
            collect_ddd(&p, out);
        } else if p.extension().is_some_and(|x| x.eq_ignore_ascii_case("ddd")) {
            out.push(p);
        }
    }
}

/// Reads every .ddd file below `dir`. `parse(bytes, is_vehicle)` runs tachoparser in `-vu` or `-card` mode.
pub fn load_folder(
    dir: &std::path::Path,
    parse: impl Fn(&[u8], bool) -> Result<Value, String>,
) -> FolderData {
    let mut paths = Vec::new();
    collect_ddd(dir, &mut paths);
    paths.sort();
    let (mut downloads, mut vehicles, mut errors) = (Vec::new(), Vec::new(), Vec::new());
    for p in paths {
        let name = p.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
        let bytes = match std::fs::read(&p) {
            Ok(b) => b,
            Err(e) => {
                errors.push(format!("{name}: {e}"));
                continue;
            }
        };
        if is_vehicle_file(&bytes) {
            match parse(&bytes, true) {
                Ok(v) => match vehicle::parse_vehicle(&name, &v) {
                    Some(x) => vehicles.push(x),
                    None => errors.push(format!("{name}: no vehicle identification found")),
                },
                Err(e) => errors.push(format!("{name}: {e}")),
            }
            continue;
        }
        match parse(&bytes, false) {
            Ok(v) => match parse_card(&name, &v) {
                Some(d) => downloads.push(d),
                None => errors.push(format!("{name}: no driver identification found")),
            },
            Err(e) => errors.push(format!("{name}: {e}")),
        }
    }
    let vehicles = vehicle::merge_vehicles(vehicles);
    let mut drivers = merge(downloads);
    for d in &mut drivers {
        d.comparisons = compare::compare(d, &vehicles);
    }
    FolderData { drivers, vehicles, errors }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn card(card: &str, days: &[(&str, Vec<(u64, u64)>)]) -> Value {
        let recs: Vec<Value> = days
            .iter()
            .map(|(date, ch)| {
                json!({
                    "activity_record_date": format!("{date}T00:00:00Z"),
                    "activity_day_distance": 10,
                    "activity_change_info": ch.iter().map(|(m, w)| json!({"minutes": m, "work_type": w, "card_present": true, "team": false, "driver": true})).collect::<Vec<_>>()
                })
            })
            .collect();
        json!({
            "card_identification_and_driver_card_holder_identification_1": {
                "card_identification": {"card_number": card, "card_expiry_date": "2030-01-01T00:00:00Z"},
                "driver_card_holder_identification": {"card_holder_name": {"holder_surname": "Test", "holder_first_names": "T"}}
            },
            "card_driver_activity_1": {"decoded_activity_daily_records": recs},
            "card_vehicles_used_1": {"card_vehicle_records": []}
        })
    }

    #[test]
    fn coverage_gaps_between_downloads() {
        let r = |a: &str, b: &str| (a.to_string(), b.to_string());
        let gaps = coverage_gaps(&[r("2026-03-01", "2026-03-31"), r("2026-01-01", "2026-02-10"), r("2026-02-01", "2026-02-15")]);
        assert_eq!(gaps, vec![Gap { from: "2026-02-16".into(), to: "2026-02-28".into() }]);
        assert!(coverage_gaps(&[r("2026-01-01", "2026-01-31"), r("2026-02-01", "2026-02-05")]).is_empty());
    }

    #[test]
    fn segments_end_at_next_change_and_merge_equal_neighbours() {
        let ch = vec![
            json!({"minutes": 0, "work_type": 0, "card_present": true, "team": false}),
            json!({"minutes": 360, "work_type": 3, "card_present": true, "team": false}),
            json!({"minutes": 400, "work_type": 3, "card_present": true, "team": false}),
            json!({"minutes": 600, "work_type": 2, "card_present": true, "team": false}),
        ];
        let s = segments(&ch);
        assert_eq!(s.len(), 3);
        assert_eq!((s[1].start_min, s[1].end_min, s[1].activity), (360, 600, "driving"));
        assert_eq!(s[2].end_min, 1440);
    }

    #[test]
    fn newer_download_wins_for_overlapping_day() {
        let old = card("C1", &[("2026-09-12", vec![(0, 0)]), ("2026-09-13", vec![(0, 0), (400, 3)])]);
        let new = card("C1", &[("2026-09-13", vec![(0, 0), (400, 3), (900, 0)]), ("2026-09-14", vec![(0, 0)])]);
        // order of import must not matter
        let drivers = merge(vec![
            parse_card("new.ddd", &new).unwrap(),
            parse_card("old.ddd", &old).unwrap(),
        ]);
        assert_eq!(drivers.len(), 1);
        let d = &drivers[0];
        assert_eq!(d.days.len(), 3);
        assert_eq!(d.days[1].segments.len(), 3, "2026-09-13 must come from the newer file");
        assert_eq!(d.files.len(), 2);
    }

    #[test]
    fn vehicle_file_detection() {
        assert!(is_vehicle_file(&[0x76, 0x01]));
        assert!(!is_vehicle_file(&[0x00, 0x02]));
    }
}

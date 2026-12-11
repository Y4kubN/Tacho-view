//! Vehicle unit (VU) downloads: tachoparser `-vu` JSON to merged per-vehicle history.

use crate::{coverage_gaps, range_of, s, segments, Day, Gap};
use serde::Serialize;
use serde_json::Value;
use std::collections::BTreeMap;

#[derive(Serialize, Clone, Debug)]
pub struct CardSession {
    pub card_number: String,
    pub name: String,
    /// 0 = driver slot, 1 = co-driver slot
    pub slot: u8,
    pub inserted: String,
    pub withdrawn: String,
    pub km_inserted: u64,
    pub km_withdrawn: u64,
}

#[derive(Serialize, Clone, Debug)]
pub struct VehicleDay {
    #[serde(flatten)]
    pub day: Day,
    pub odometer_midnight: u64,
    pub sessions: Vec<CardSession>,
}

#[derive(Serialize, Clone, Debug)]
pub struct VuEvent {
    pub code: u64,
    pub begin: String,
    pub end: String,
    pub card_number: String,
    pub max_speed: Option<u64>,
}

#[derive(Serialize, Clone, Debug)]
pub struct Calibration {
    pub purpose: u64,
    pub workshop: String,
    pub time: String,
    pub odometer: Option<u64>,
}

#[derive(Serialize, Clone, Debug, Default)]
pub struct Vehicle {
    pub vin: String,
    pub registration: String,
    pub vu_manufacturer: String,
    pub vu_manufactured: String,
    pub days: Vec<VehicleDay>,
    pub events: Vec<VuEvent>,
    pub calibrations: Vec<Calibration>,
    pub files: Vec<String>,
    /// Newest download time over all files (ISO, UTC).
    pub last_download: String,
    pub gaps: Vec<Gap>,
    #[serde(skip)]
    pub ranges: Vec<(String, String)>,
}

fn arr(v: &Value) -> &[Value] {
    v.as_array().map(|a| a.as_slice()).unwrap_or(&[])
}

fn event(r: &Value) -> VuEvent {
    VuEvent {
        code: r["event_type"].as_u64().or(r["fault_type"].as_u64()).unwrap_or(0),
        begin: s(r, &["event_begin_time"]) + &s(r, &["fault_begin_time"]),
        end: s(r, &["event_end_time"]) + &s(r, &["fault_end_time"]),
        card_number: s(r, &["card_number_driver_slot_begin", "card_number"]),
        max_speed: r["max_speed_value"].as_u64(),
    }
}

/// Reads tachoparser `-vu` JSON. Returns None when the file holds no vehicle identification.
pub fn parse_vehicle(file: &str, v: &Value) -> Option<Vehicle> {
    let o = &v["vu_overview_1"];
    let vin = s(o, &["vehicle_identification_number"]);
    if vin.is_empty() {
        return None;
    }
    let days: Vec<VehicleDay> = arr(&v["vu_activities_1"])
        .iter()
        .filter_map(|a| {
            let date = a["time_real"].as_str()?.get(..10)?.to_string();
            // driver slot only; the co-driver slot is interleaved in the same list
            let changes: Vec<Value> = arr(&a["vu_activity_daily_data"]["activity_change_info"])
                .iter()
                .filter(|c| c["driver"].as_bool().unwrap_or(true))
                .cloned()
                .collect();
            let sessions = arr(&a["vu_card_iw_data"]["vu_card_iw_records"])
                .iter()
                .map(|r| CardSession {
                    card_number: s(r, &["full_card_number", "card_number"]),
                    name: format!(
                        "{} {}",
                        s(r, &["card_holder_name", "holder_first_names"]),
                        s(r, &["card_holder_name", "holder_surname"])
                    )
                    .trim()
                    .to_string(),
                    slot: r["card_slot_number"].as_u64().unwrap_or(0) as u8,
                    inserted: s(r, &["card_insertion_time"]),
                    withdrawn: s(r, &["card_withdrawal_time"]),
                    km_inserted: r["vehicle_odometer_value_at_insertion"].as_u64().unwrap_or(0),
                    km_withdrawn: r["vehicle_odometer_value_at_withdrawal"].as_u64().unwrap_or(0),
                })
                .collect();
            Some(VehicleDay {
                day: Day { date, distance_km: 0, segments: segments(&changes) },
                odometer_midnight: a["odometer_value_midnight"].as_u64().unwrap_or(0),
                sessions,
            })
        })
        .collect();
    let mut events = Vec::new();
    for e in arr(&v["vu_events_and_faults_1"]) {
        events.extend(arr(&e["vu_event_data"]["vu_event_records"]).iter().map(event));
        events.extend(arr(&e["vu_fault_data"]["vu_fault_records"]).iter().map(event));
        events.extend(arr(&e["vu_over_speeding_event_data"]["vu_over_speeding_event_records"]).iter().map(event));
    }
    let mut calibrations = Vec::new();
    let mut vu_manufacturer = String::new();
    let mut vu_manufactured = String::new();
    for t in arr(&v["vu_technical_data_1"]) {
        vu_manufacturer = s(t, &["vu_identification", "vu_manufacturer_name"]);
        vu_manufactured = s(t, &["vu_identification", "vu_manufacturing_date"]);
        calibrations.extend(arr(&t["vu_calibration_data"]["vu_calibration_records"]).iter().map(|r| Calibration {
            purpose: r["calibration_purpose"].as_u64().unwrap_or(0),
            workshop: s(r, &["workshop_name"]),
            // a time adjustment record carries both values; the new one is the calibration time
            time: Some(s(r, &["new_time_value"])).filter(|t| !t.is_empty() && !t.starts_with("1970")).unwrap_or_else(|| s(r, &["old_time_value"])),
            odometer: r["new_odometer_value"].as_u64(),
        }));
    }
    let ranges = range_of(days.iter().map(|d| &d.day.date));
    Some(Vehicle {
        last_download: s(o, &["current_date_time"]),
        gaps: Vec::new(),
        ranges,
        vin,
        registration: s(o, &["vehicle_registration_identification", "vehicle_registration_number"]),
        vu_manufacturer,
        vu_manufactured,
        days,
        events,
        calibrations,
        files: vec![file.to_string()],
    })
}

/// Merges downloads per VIN: newest download wins per day; events and calibrations are de-duplicated.
pub fn merge_vehicles(mut list: Vec<Vehicle>) -> Vec<Vehicle> {
    list.sort_by_key(|v| v.days.iter().map(|d| d.day.date.clone()).max().unwrap_or_default());
    let mut by_vin: BTreeMap<String, (Vehicle, BTreeMap<String, VehicleDay>, BTreeMap<String, VuEvent>, BTreeMap<String, Calibration>)> =
        BTreeMap::new();
    for v in list {
        let e = by_vin
            .entry(v.vin.clone())
            .or_insert_with(|| (v.clone(), BTreeMap::new(), BTreeMap::new(), BTreeMap::new()));
        e.0.registration = v.registration.clone();
        if !v.vu_manufacturer.is_empty() {
            e.0.vu_manufacturer = v.vu_manufacturer.clone();
            e.0.vu_manufactured = v.vu_manufactured.clone();
        }
        for f in &v.files {
            if !e.0.files.contains(f) {
                e.0.files.push(f.clone());
                e.0.ranges.extend(v.ranges.iter().cloned());
            }
        }
        e.0.last_download = e.0.last_download.clone().max(v.last_download.clone());
        for d in v.days {
            e.1.insert(d.day.date.clone(), d);
        }
        for ev in v.events {
            e.2.insert(format!("{}|{}|{}", ev.begin, ev.code, ev.card_number), ev);
        }
        for c in v.calibrations {
            e.3.insert(format!("{}|{}", c.time, c.purpose), c);
        }
    }
    by_vin
        .into_values()
        .map(|(mut v, days, events, cals)| {
            v.days = days.into_values().collect();
            // the VU records only the midnight odometer, so a day's distance is the difference to the next day
            let next: Vec<u64> = v.days.iter().skip(1).map(|d| d.odometer_midnight).collect();
            for (d, n) in v.days.iter_mut().zip(next) {
                d.day.distance_km = n.saturating_sub(d.odometer_midnight) as u32;
            }
            v.events = events.into_values().rev().collect();
            v.calibrations = cals.into_values().rev().collect();
            v.gaps = coverage_gaps(&v.ranges);
            v
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn vu(day_list: &[(&str, u64)]) -> Value {
        json!({
            "vu_overview_1": {"vehicle_identification_number": "VIN1", "vehicle_registration_identification": {"vehicle_registration_number": "1AB2345"}},
            "vu_activities_1": day_list.iter().map(|(d, km)| json!({
                "time_real": format!("{d}T23:59:59Z"),
                "odometer_value_midnight": km,
                "vu_card_iw_data": {"vu_card_iw_records": null},
                "vu_activity_daily_data": {"activity_change_info": [
                    {"driver": true, "minutes": 0, "work_type": 0, "card_present": false, "team": false},
                    {"driver": false, "minutes": 10, "work_type": 2, "card_present": false, "team": false},
                    {"driver": true, "minutes": 60, "work_type": 3, "card_present": true, "team": false}
                ]}
            })).collect::<Vec<_>>(),
            "vu_events_and_faults_1": [{"vu_event_data": {"vu_event_records": [{"event_type": 7, "event_begin_time": "2026-01-01T10:00:00Z", "event_end_time": "2026-01-01T10:01:00Z", "card_number_driver_slot_begin": {"card_number": "C1"}}]}}]
        })
    }

    #[test]
    fn merges_vehicle_downloads_and_ignores_codriver_slot() {
        let a = parse_vehicle("a", &vu(&[("2026-08-01", 100), ("2026-08-02", 150)])).unwrap();
        let b = parse_vehicle("b", &vu(&[("2026-08-02", 160), ("2026-08-03", 200)])).unwrap();
        let v = merge_vehicles(vec![b, a]);
        assert_eq!(v.len(), 1);
        assert_eq!(v[0].days.len(), 3);
        assert_eq!(v[0].days[1].odometer_midnight, 160, "newer download wins");
        assert_eq!(v[0].days[1].day.distance_km, 40, "km from midnight odometer difference");
        assert_eq!(v[0].days[0].day.segments.len(), 2, "co-driver change must not split the driver lane");
        assert_eq!(v[0].events.len(), 1, "same event from two files counted once");
    }
}

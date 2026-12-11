//! Card against vehicle unit: while the driver's card sat in the driver slot of a vehicle, both devices
//! recorded the same driving. A difference points at a missing download, a wrong clock or a card used elsewhere.

use crate::rules::minutes_of;
use crate::vehicle::Vehicle;
use crate::{Day, Driver};
use serde::Serialize;

/// Differences up to this many minutes are rounding (the two devices cut records at different seconds).
const TOLERANCE_MIN: i64 = 5;

#[derive(Serialize, Clone, Debug, PartialEq)]
pub struct Comparison {
    pub registration: String,
    /// UTC ISO times of the card session
    pub from: String,
    pub to: String,
    pub card_driving_min: i64,
    pub vehicle_driving_min: i64,
    /// "ok" | "differs" | "not_in_vehicle" (the card lists the vehicle, the vehicle unit has no session of this card)
    pub status: &'static str,
}

fn driving_between<'a>(days: impl Iterator<Item = &'a Day>, from: i64, to: i64) -> i64 {
    days.filter_map(|d| Some((crate::rules::day_index(&d.date)? * 1440, d)))
        .flat_map(|(base, d)| {
            d.segments.iter().filter(|s| s.activity == "driving").map(move |s| (base + s.start_min as i64, base + s.end_min as i64))
        })
        .map(|(a, b)| (b.min(to) - a.max(from)).max(0))
        .sum()
}

/// Same card number without the renewal and replacement digits at the end.
fn same_card(a: &str, b: &str) -> bool {
    a.len() >= 14 && b.len() >= 14 && a[..14] == b[..14]
}

/// Only periods both devices cover can be compared, so sessions outside the card's days are skipped.
pub fn compare(driver: &Driver, vehicles: &[Vehicle]) -> Vec<Comparison> {
    let has_card_day = |ts: &str| ts.get(..10).is_some_and(|d| driver.days.iter().any(|x| x.date == d));
    let mut out = Vec::new();
    for v in vehicles {
        let sessions: Vec<_> = v
            .days
            .iter()
            .flat_map(|d| &d.sessions)
            .filter(|s| s.slot == 0 && same_card(&s.card_number, &driver.card_number))
            .collect();
        for s in &sessions {
            let (Some(from), Some(to)) = (minutes_of(&s.inserted), minutes_of(&s.withdrawn)) else { continue };
            if to <= from || !has_card_day(&s.inserted) {
                continue;
            }
            let card = driving_between(driver.days.iter(), from, to);
            let vehicle = driving_between(v.days.iter().map(|d| &d.day), from, to);
            let status = if (card - vehicle).abs() > TOLERANCE_MIN { "differs" } else { "ok" };
            out.push(Comparison { registration: v.registration.clone(), from: s.inserted.clone(), to: s.withdrawn.clone(), card_driving_min: card, vehicle_driving_min: vehicle, status });
        }
        for u in driver.vehicles.iter().filter(|u| u.registration == v.registration) {
            let (Some(from), Some(to)) = (minutes_of(&u.first_use), minutes_of(&u.last_use)) else { continue };
            let in_vehicle_data = u.first_use.get(..10).is_some_and(|d| v.days.iter().any(|x| x.day.date == d));
            let seen = sessions.iter().any(|s| {
                matches!((minutes_of(&s.inserted), minutes_of(&s.withdrawn)), (Some(a), Some(b)) if a < to + 2 && b > from - 2)
            });
            if in_vehicle_data && has_card_day(&u.first_use) && !seen {
                out.push(Comparison {
                    registration: v.registration.clone(),
                    from: u.first_use.clone(),
                    to: u.last_use.clone(),
                    card_driving_min: driving_between(driver.days.iter(), from, to),
                    vehicle_driving_min: 0,
                    status: "not_in_vehicle",
                });
            }
        }
    }
    out.sort_by(|a, b| b.from.cmp(&a.from));
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::vehicle::{CardSession, VehicleDay};
    use crate::{Segment, VehicleUse};

    fn day(date: &str, driving: (u16, u16)) -> Day {
        let seg = |a, b, act| Segment { start_min: a, end_min: b, activity: act, card_present: true, team: false };
        Day { date: date.into(), distance_km: 0, segments: vec![seg(0, driving.0, "rest"), seg(driving.0, driving.1, "driving"), seg(driving.1, 1440, "rest")] }
    }

    fn setup(vehicle_driving: (u16, u16), session_card: &str) -> (Driver, Vec<Vehicle>) {
        let driver = Driver {
            card_number: "0000000001ABC000".into(),
            days: vec![day("2026-12-07", (480, 540))],
            vehicles: vec![VehicleUse { registration: "1AB2345".into(), first_use: "2026-12-07T07:55:00Z".into(), last_use: "2026-12-07T10:00:00Z".into(), odometer_begin: 0, odometer_end: 0 }],
            ..Default::default()
        };
        let session = CardSession { card_number: session_card.into(), name: String::new(), slot: 0, inserted: "2026-12-07T07:55:00Z".into(), withdrawn: "2026-12-07T10:00:00Z".into(), km_inserted: 0, km_withdrawn: 0 };
        let vehicle = Vehicle {
            registration: "1AB2345".into(),
            days: vec![VehicleDay { day: day("2026-12-07", vehicle_driving), odometer_midnight: 0, sessions: vec![session] }],
            ..Default::default()
        };
        (driver, vec![vehicle])
    }

    #[test]
    fn same_driving_on_card_and_vehicle_is_ok() {
        let (d, v) = setup((480, 540), "0000000001ABC001"); // renewal digit differs
        let c = compare(&d, &v);
        assert_eq!(c.len(), 1);
        assert_eq!((c[0].status, c[0].card_driving_min, c[0].vehicle_driving_min), ("ok", 60, 60));
    }

    #[test]
    fn different_driving_is_reported() {
        let (d, v) = setup((480, 510), "0000000001ABC000");
        assert_eq!(compare(&d, &v)[0].status, "differs");
    }

    #[test]
    fn card_use_without_vehicle_session_is_reported() {
        let (d, v) = setup((480, 540), "0000000009ZZZ000"); // session of another card
        let c = compare(&d, &v);
        assert_eq!(c.len(), 1);
        assert_eq!(c[0].status, "not_in_vehicle");
    }
}

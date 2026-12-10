//! Driving and rest time checks after Regulation (EC) 561/2006 (as amended by 2020/1054).
//! Simplified: ferry/train interruptions, article 12 exceptions, multi-manning and
//! compensation of reduced weekly rests are not evaluated. Days without a card record count as rest.

use crate::Day;
use serde::Serialize;

#[derive(Serialize, Clone, Debug, PartialEq)]
pub struct Violation {
    pub rule: &'static str,
    /// UTC, "YYYY-MM-DD HH:MM"
    pub at: String,
    pub value_min: i64,
    pub limit_min: i64,
    /// "MI" | "SI" | "VSI" | "MSI", or "" when the data does not say how serious it is
    pub severity: &'static str,
}

#[derive(Clone, Copy, PartialEq, Debug)]
enum Kind {
    Rest,
    Other,
    Driving,
}

#[derive(Clone, Copy, Debug)]
struct Iv {
    start: i64,
    end: i64,
    kind: Kind,
}

impl Iv {
    fn len(&self) -> i64 {
        self.end - self.start
    }
}

/// Days since 1970-01-01 (H. Hinnant's days_from_civil).
pub fn days_from_civil(y: i64, m: i64, d: i64) -> i64 {
    let y = if m <= 2 { y - 1 } else { y };
    let era = y.div_euclid(400);
    let yoe = y - era * 400;
    let doy = (153 * (if m > 2 { m - 3 } else { m + 9 }) + 2) / 5 + d - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146097 + doe - 719468
}

pub(crate) fn civil_from_days(z: i64) -> (i64, i64, i64) {
    let z = z + 719468;
    let era = z.div_euclid(146097);
    let doe = z - era * 146097;
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    (if m <= 2 { yoe + era * 400 + 1 } else { yoe + era * 400 }, m, d)
}

fn fmt(min: i64) -> String {
    let (y, m, d) = civil_from_days(min.div_euclid(1440));
    let r = min.rem_euclid(1440);
    format!("{y:04}-{m:02}-{d:02} {:02}:{:02}", r / 60, r % 60)
}

pub(crate) fn day_index(date: &str) -> Option<i64> {
    let p: Vec<i64> = date.split('-').map(|x| x.parse().ok()).collect::<Option<_>>()?;
    Some(days_from_civil(*p.first()?, *p.get(1)?, *p.get(2)?))
}

/// Continuous timeline in UTC minutes since epoch; gaps between records become rest.
fn timeline(days: &[Day]) -> Vec<Iv> {
    fn add(out: &mut Vec<Iv>, iv: Iv) {
        match out.last_mut() {
            Some(last) if last.kind == iv.kind && last.end == iv.start => last.end = iv.end,
            _ => out.push(iv),
        }
    }
    let mut out: Vec<Iv> = Vec::new();
    let mut push = |iv: Iv| {
        if let Some(end) = out.last().map(|l| l.end).filter(|&e| iv.start > e) {
            add(&mut out, Iv { start: end, end: iv.start, kind: Kind::Rest });
        }
        add(&mut out, iv);
    };
    for d in days {
        let Some(base) = day_index(&d.date).map(|i| i * 1440) else { continue };
        for s in &d.segments {
            let kind = match s.activity {
                "driving" => Kind::Driving,
                "rest" => Kind::Rest,
                _ => Kind::Other,
            };
            push(Iv { start: base + s.start_min as i64, end: base + s.end_min as i64, kind });
        }
    }
    out
}

fn v(rule: &'static str, at: i64, value: i64, limit: i64) -> Violation {
    Violation { rule, at: fmt(at), value_min: value, limit_min: limit, severity: severity(rule, value, limit) }
}

/// Category per Annex III of Directive 2006/22/EC as replaced by Delegated Directive (EU) 2024/846
/// (rows B5–B16, C1–C3, D4–D6, D19–D21). `steps` are the lower bounds of SI, VSI and MSI.
fn severity(rule: &str, value: i64, limit: i64) -> &'static str {
    let h = |x: f64| (x * 60.0) as i64;
    let over = |steps: &[i64]| ["MI", "SI", "VSI", "MSI"][steps.iter().filter(|&&s| value >= s).count()];
    match rule {
        "daily_driving" => over(&[h(11.0), h(12.0), h(15.0)]),
        "weekly_driving" => over(&[h(60.0), h(65.0), h(70.0)]),
        "biweekly_driving" => over(&[h(100.0), h(105.0), h(112.5)]),
        "continuous_driving" => over(&[h(5.0), h(6.0)]),
        // value is the gap since the last weekly rest; the table counts the hours past six days
        "weekly_rest_late" => ["MI", "SI", "VSI"][[h(3.0), h(12.0)].iter().filter(|&&s| value - limit >= s).count()],
        // shorter rest is worse: 8–9 h MI, 7–8 h SI, under 7 h VSI
        "daily_rest" => ["MI", "SI", "VSI"][[h(8.0), h(7.0)].iter().filter(|&&s| value < s).count()],
        _ => "",
    }
}

/// Monday-based week number (1970-01-01 was a Thursday).
fn week_of(min: i64) -> i64 {
    (min.div_euclid(1440) + 3).div_euclid(7)
}

pub fn check(days: &[Day]) -> Vec<Violation> {
    let tl = timeline(days);
    let mut out = Vec::new();

    // Art. 7: max 4.5 h driving, then 45 min break (or 15 + 30 in this order).
    let (mut drive, mut part15, mut block_start) = (0i64, false, 0i64);
    for iv in &tl {
        match iv.kind {
            Kind::Driving => {
                if drive == 0 {
                    block_start = iv.start;
                }
                drive += iv.len();
            }
            Kind::Rest if iv.len() >= 45 || (part15 && iv.len() >= 30) => {
                if drive > 270 {
                    out.push(v("continuous_driving", block_start, drive, 270));
                }
                drive = 0;
                part15 = false;
            }
            Kind::Rest if iv.len() >= 15 => part15 = true,
            _ => {}
        }
    }
    if drive > 270 {
        out.push(v("continuous_driving", block_start, drive, 270));
    }

    // Art. 6(1): daily driving between two daily rests (>= 9 h) max 9 h, 10 h twice a week.
    let mut extensions: std::collections::BTreeMap<i64, Vec<i64>> = Default::default();
    let (mut period_drive, mut period_start) = (0i64, None::<i64>);
    let mut close = |drive: i64, start: Option<i64>, out: &mut Vec<Violation>| {
        if let Some(st) = start {
            if drive > 600 {
                out.push(v("daily_driving", st, drive, 600));
            } else if drive > 540 {
                extensions.entry(week_of(st)).or_default().push(st);
            }
        }
    };
    for iv in &tl {
        if iv.kind == Kind::Rest && iv.len() >= 540 {
            close(period_drive, period_start, &mut out);
            period_drive = 0;
            period_start = None;
        } else {
            period_start.get_or_insert(iv.start);
            if iv.kind == Kind::Driving {
                period_drive += iv.len();
            }
        }
    }
    close(period_drive, period_start, &mut out);
    for starts in extensions.values() {
        for &st in starts.iter().skip(2) {
            out.push(v("daily_driving_extensions", st, starts.len() as i64, 2));
        }
    }

    // Art. 6(2), 6(3): weekly driving max 56 h, two consecutive weeks max 90 h.
    let mut weekly: std::collections::BTreeMap<i64, i64> = Default::default();
    for iv in tl.iter().filter(|i| i.kind == Kind::Driving) {
        let mut t = iv.start;
        while t < iv.end {
            let w = week_of(t);
            let w_end = ((w * 7 - 3 + 7) * 1440).min(iv.end);
            *weekly.entry(w).or_default() += w_end - t;
            t = w_end;
        }
    }
    let week_start = |w: i64| (w * 7 - 3) * 1440;
    for (&w, &m) in &weekly {
        if m > 3360 {
            out.push(v("weekly_driving", week_start(w), m, 3360));
        }
        let pair = m + weekly.get(&(w + 1)).copied().unwrap_or(0);
        if pair > 5400 {
            out.push(v("biweekly_driving", week_start(w), pair, 5400));
        }
    }

    // Art. 8(2): within 24 h after the end of a daily/weekly rest a new daily rest
    // of 11 h (reduced 9 h, max 3 times between weekly rests, or split 3 h + 9 h).
    let long_rests: Vec<&Iv> = tl.iter().filter(|i| i.kind == Kind::Rest && i.len() >= 540).collect();
    let mut reduced = 0;
    for (i, r) in long_rests.iter().enumerate() {
        if r.len() >= 1440 {
            reduced = 0;
        }
        let (from, to) = (r.end, r.end + 1440);
        if !tl.iter().any(|x| x.kind != Kind::Rest && x.start < to && x.end > from) {
            continue;
        }
        if long_rests.get(i + 1).is_none() && tl.last().is_some_and(|l| l.end < to) {
            continue; // data ends inside this window
        }
        let rests: Vec<i64> = tl
            .iter()
            .filter(|x| x.kind == Kind::Rest && x.start < to && x.end > from)
            .map(|x| x.end.min(to) - x.start.max(from))
            .collect();
        let best = rests.iter().copied().max().unwrap_or(0);
        let split = rests.iter().position(|&l| l >= 180).is_some_and(|p| rests[p + 1..].iter().any(|&l| l >= 540));
        if best >= 660 || split {
            continue;
        }
        if best >= 540 {
            reduced += 1;
            if reduced > 3 {
                out.push(v("reduced_daily_rests", from, reduced, 3));
            }
        } else {
            out.push(v("daily_rest", from, best, 540));
        }
    }

    // Art. 8(6): weekly rest (45 h, reduced 24 h) at the latest after 6 x 24 h;
    // in any two consecutive weeks at least one regular (45 h) weekly rest.
    let weekly_rests: Vec<&Iv> = tl.iter().filter(|i| i.kind == Kind::Rest && i.len() >= 1440).collect();
    for pair in weekly_rests.windows(2) {
        let gap = pair[1].start - pair[0].end;
        if gap > 8640 {
            out.push(v("weekly_rest_late", pair[0].end, gap, 8640));
        }
    }
    let mut regular: std::collections::BTreeSet<i64> = Default::default();
    let mut worked: std::collections::BTreeSet<i64> = Default::default();
    for iv in &tl {
        if iv.kind == Kind::Rest && iv.len() >= 2700 {
            regular.insert(week_of(iv.start));
        } else if iv.kind != Kind::Rest {
            worked.insert(week_of(iv.start));
        }
    }
    for &w in &worked {
        let both_worked = worked.contains(&(w + 1));
        if both_worked && !regular.contains(&w) && !regular.contains(&(w + 1)) {
            out.push(v("reduced_weekly_rests", week_start(w), 0, 2700));
        }
    }

    out.sort_by(|a, b| a.at.cmp(&b.at));
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn severity_follows_annex_iii_thresholds() {
        assert_eq!(severity("daily_driving", 630, 600), "MI");
        assert_eq!(severity("daily_driving", 660, 600), "SI");
        assert_eq!(severity("daily_driving", 900, 600), "MSI");
        assert_eq!(severity("weekly_driving", 3400, 3360), "MI");
        assert_eq!(severity("weekly_driving", 4200, 3360), "MSI");
        assert_eq!(severity("continuous_driving", 280, 270), "MI");
        assert_eq!(severity("continuous_driving", 400, 270), "VSI");
        assert_eq!(severity("daily_rest", 509, 540), "MI");
        assert_eq!(severity("daily_rest", 443, 540), "SI");
        assert_eq!(severity("daily_rest", 300, 540), "VSI");
        assert_eq!(severity("weekly_rest_late", 8640 + 100, 8640), "MI");
        assert_eq!(severity("weekly_rest_late", 8640 + 800, 8640), "VSI");
        assert_eq!(severity("reduced_weekly_rests", 0, 2700), "");
    }
    use crate::Segment;

    /// Builds days from (date, [(start_min, end_min, activity)]) with the rest of each day as rest.
    fn days(spec: &[(&str, &[(u16, u16, &'static str)])]) -> Vec<Day> {
        spec.iter()
            .map(|(date, segs)| {
                let mut out = Vec::new();
                let mut t = 0;
                for &(a, b, act) in segs.iter() {
                    if a > t {
                        out.push(Segment { start_min: t, end_min: a, activity: "rest", card_present: true, team: false });
                    }
                    out.push(Segment { start_min: a, end_min: b, activity: act, card_present: true, team: false });
                    t = b;
                }
                if t < 1440 {
                    out.push(Segment { start_min: t, end_min: 1440, activity: "rest", card_present: true, team: false });
                }
                Day { date: date.to_string(), distance_km: 0, segments: out }
            })
            .collect()
    }

    fn rules(v: &[Violation]) -> Vec<&str> {
        v.iter().map(|x| x.rule).collect()
    }

    #[test]
    fn calendar_math() {
        assert_eq!(days_from_civil(1970, 1, 1), 0);
        assert_eq!(fmt(days_from_civil(2026, 12, 7) * 1440 + 605), "2026-12-07 10:05");
        assert_eq!(week_of(days_from_civil(2026, 12, 7) * 1440), week_of(days_from_civil(2026, 12, 13) * 1440 + 1439));
        assert_ne!(week_of(days_from_civil(2026, 12, 6) * 1440), week_of(days_from_civil(2026, 12, 7) * 1440));
    }

    #[test]
    fn legal_day_has_no_violations() {
        // 8:00-12:30 driving, 45 min break, 13:15-17:45 driving = 9 h
        let d = days(&[("2026-12-07", &[(480, 750, "driving"), (795, 1065, "driving")])]);
        assert!(check(&d).is_empty(), "{:?}", check(&d));
    }

    #[test]
    fn continuous_driving_and_split_break() {
        // 4:40 driving without a break
        let bad = days(&[("2026-12-07", &[(480, 760, "driving")])]);
        assert_eq!(rules(&check(&bad)), vec!["continuous_driving"]);
        // 2 h, 15 min break, 2 h, 30 min break, 2 h: legal split
        let ok = days(&[("2026-12-07", &[(480, 600, "driving"), (615, 735, "driving"), (765, 885, "driving")])]);
        assert!(check(&ok).is_empty(), "{:?}", check(&ok));
        // 30 min then 15 min is the wrong order: 2+2+2 h counts as one block
        let wrong = days(&[("2026-12-07", &[(480, 600, "driving"), (630, 750, "driving"), (765, 885, "driving")])]);
        assert_eq!(rules(&check(&wrong)), vec!["continuous_driving"]);
    }

    #[test]
    fn daily_driving_over_10h() {
        // 3 x 3:40 driving with 45 min breaks = 11 h
        let d = days(&[("2026-12-07", &[(300, 520, "driving"), (565, 785, "driving"), (830, 1050, "driving")])]);
        assert_eq!(rules(&check(&d)), vec!["daily_driving"]);
    }

    #[test]
    fn third_10h_day_in_a_week() {
        let day: &[(u16, u16, &str)] = &[(300, 540, "driving"), (585, 825, "driving"), (870, 990, "driving")]; // 10 h
        let d = days(&[("2026-12-07", day), ("2026-12-08", day), ("2026-12-09", day)]);
        assert_eq!(rules(&check(&d)), vec!["daily_driving_extensions"]);
    }

    #[test]
    fn short_daily_rest() {
        // work 6:00-22:00 then 8 h rest, then work again 6:00
        let d = days(&[("2026-12-06", &[]), ("2026-12-07", &[(360, 600, "driving"), (645, 1320, "work")]), ("2026-12-08", &[(360, 600, "work")])]);
        assert!(rules(&check(&d)).contains(&"daily_rest"), "{:?}", check(&d));
    }

    #[test]
    fn weekly_driving_over_56h() {
        let day: &[(u16, u16, &str)] = &[(300, 570, "driving"), (615, 885, "driving")]; // 9 h
        let week: Vec<(&str, &[(u16, u16, &str)])> =
            ["2026-12-07", "2026-12-08", "2026-12-09", "2026-12-10", "2026-12-11", "2026-12-12", "2026-12-13"].iter().map(|d| (*d, day)).collect();
        let r = check(&days(&week));
        assert!(rules(&r).contains(&"weekly_driving"), "{:?}", r);
    }

    #[test]
    fn two_weeks_without_regular_weekly_rest() {
        let day: &[(u16, u16, &str)] = &[(360, 600, "driving")];
        let sat_off: &[(u16, u16, &str)] = &[(1080, 1200, "work")]; // rest Fri 10:00 -> Sat 18:00 = 32 h
        let mut spec: Vec<(&str, &[(u16, u16, &str)])> = Vec::new();
        for d in ["2026-11-30", "2026-12-01", "2026-12-02", "2026-12-03", "2026-12-04"] { spec.push((d, day)); }
        spec.push(("2026-12-05", sat_off));
        spec.push(("2026-12-06", day));
        for d in ["2026-12-07", "2026-12-08", "2026-12-09", "2026-12-10", "2026-12-11"] { spec.push((d, day)); }
        spec.push(("2026-12-12", sat_off));
        spec.push(("2026-12-13", day));
        let r = check(&days(&spec));
        assert!(rules(&r).contains(&"reduced_weekly_rests"), "{:?}", r);
    }
}

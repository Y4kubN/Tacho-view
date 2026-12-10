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

/// Specific condition entered on the card.
#[derive(Serialize, Clone, Debug, PartialEq)]
pub struct Condition {
    /// UTC ISO time
    pub time: String,
    /// 1 / 2 = out of scope begin / end, 3 / 4 = ferry or train begin / end (Annex 1B)
    pub kind: u8,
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
    /// activity recorded while driving as a crew (two drivers)
    team: bool,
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

fn add(out: &mut Vec<Iv>, iv: Iv) {
    match out.last_mut() {
        Some(last) if last.kind == iv.kind && last.end == iv.start && (iv.kind == Kind::Rest || last.team == iv.team) => last.end = iv.end,
        _ => out.push(iv),
    }
}

/// UTC minutes since epoch of "YYYY-MM-DDTHH:MM..." or "YYYY-MM-DD HH:MM".
pub(crate) fn minutes_of(ts: &str) -> Option<i64> {
    let h: i64 = ts.get(11..13)?.parse().ok()?;
    let m: i64 = ts.get(14..16)?.parse().ok()?;
    Some(day_index(ts.get(..10)?)? * 1440 + h * 60 + m)
}

/// (start, end) of every `begin`..`begin + 1` pair; a period still open at the end of the data runs on.
fn condition_periods(conds: &[Condition], begin: u8) -> Vec<(i64, i64)> {
    let mut ev: Vec<(i64, u8)> = conds.iter().filter_map(|c| Some((minutes_of(&c.time)?, c.kind))).collect();
    ev.sort();
    let (mut out, mut open) = (Vec::new(), None);
    for (t, k) in ev {
        if k == begin {
            open.get_or_insert(t);
        } else if k == begin + 1 {
            if let Some(s) = open.take() {
                out.push((s, t));
            }
        }
    }
    out.extend(open.map(|s| (s, i64::MAX)));
    out
}

/// Applies the card's specific conditions to the timeline: driving while "out of scope" does not count
/// as driving, and on a ferry or train up to 60 minutes of other work per crossing count as rest (Art. 9(1)).
// shortcut: the "at most two interruptions" and bunk conditions of Art. 9(1) are not checked.
fn adjust(tl: Vec<Iv>, out_of_scope: &[(i64, i64)], ferry: &[(i64, i64)]) -> Vec<Iv> {
    let mut budget = vec![60i64; ferry.len()];
    let mut out: Vec<Iv> = Vec::new();
    for iv in tl {
        let mut cuts = vec![iv.start, iv.end];
        cuts.extend(out_of_scope.iter().chain(ferry).flat_map(|&(a, b)| [a, b]).filter(|&p| p > iv.start && p < iv.end));
        cuts.sort();
        cuts.dedup();
        for w in cuts.windows(2) {
            let (s, e) = (w[0], w[1]);
            let mut piece = Iv { start: s, end: e, ..iv };
            if piece.kind == Kind::Driving && out_of_scope.iter().any(|&(a, b)| s >= a && s < b) {
                piece.kind = Kind::Other;
            }
            let crossing = ferry.iter().position(|&(a, b)| s >= a && s < b);
            if let (Kind::Other, Some(i)) = (piece.kind, crossing) {
                let take = budget[i].min(e - s);
                budget[i] -= take;
                if take > 0 {
                    add(&mut out, Iv { end: s + take, kind: Kind::Rest, ..piece });
                    piece.start = s + take;
                }
            }
            if piece.end > piece.start {
                add(&mut out, piece);
            }
        }
    }
    out
}

/// Continuous timeline in UTC minutes since epoch; gaps between records become rest.
fn timeline(days: &[Day]) -> Vec<Iv> {
    let mut out: Vec<Iv> = Vec::new();
    let mut push = |iv: Iv| {
        if let Some(end) = out.last().map(|l| l.end).filter(|&e| iv.start > e) {
            add(&mut out, Iv { start: end, end: iv.start, kind: Kind::Rest, team: false });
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
            push(Iv { start: base + s.start_min as i64, end: base + s.end_min as i64, kind, team: s.team && s.card_present });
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
    check_with(days, &[])
}

/// Like `check`, with the specific conditions (out of scope, ferry / train) from the card.
pub fn check_with(days: &[Day], conditions: &[Condition]) -> Vec<Violation> {
    let out_of_scope = condition_periods(conditions, 1);
    let tl = adjust(timeline(days), &out_of_scope, &condition_periods(conditions, 3));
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
        let from = r.end;
        // two drivers (crew): a 9 h rest is due within 30 h instead of 11 h within 24 h (Art. 8(5))
        let crew = tl.iter().any(|x| x.team && x.kind != Kind::Rest && x.start < from + 1440 && x.end > from);
        let to = from + if crew { 1800 } else { 1440 };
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
        if best >= 660 || split || (crew && best >= 540) {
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
    // Art. 8(6): a reduced weekly rest (24 to 45 h) is made up by extra rest, attached to another rest of at
    // least 9 h, before the end of the third following week. Extra = rest beyond a usual 11 h daily or 45 h weekly rest.
    let (data_start, data_end) = (tl.first().map_or(0, |i| i.start), tl.last().map_or(0, |i| i.end));
    let week_begin = |w: i64| (w * 7 - 3) * 1440;
    let weeks: std::collections::BTreeSet<i64> = tl.iter().map(|i| week_of(i.start)).collect();
    for &w in &weeks {
        if week_begin(w) < data_start || week_begin(w + 4) > data_end {
            continue; // not enough data to judge this week
        }
        let best = tl.iter().filter(|i| i.kind == Kind::Rest && week_of(i.start) == w).map(Iv::len).max().unwrap_or(0);
        if !(1440..2700).contains(&best) {
            continue;
        }
        let credit: i64 = tl
            .iter()
            .filter(|i| i.kind == Kind::Rest && i.len() >= 540 && (w + 1..=w + 3).contains(&week_of(i.start)))
            .map(|i| if i.len() >= 1440 { (i.len() - 2700).max(0) } else { (i.len() - 660).max(0) })
            .sum();
        if credit < 2700 - best {
            out.push(v("weekly_rest_not_compensated", week_begin(w), credit, 2700 - best));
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

    // infringements that begin while the driver was out of scope do not count
    out.retain(|x| !minutes_of(&x.at).is_some_and(|t| out_of_scope.iter().any(|&(a, b)| t >= a && t < b)));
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

    fn cond(time: &str, kind: u8) -> Condition {
        Condition { time: time.to_string(), kind }
    }

    /// Rest 18:00-02:30 (8.5 h), 40 min work, rest until 06:00, work again.
    fn interrupted_rest() -> Vec<Day> {
        days(&[
            ("2026-12-06", &[]),
            ("2026-12-07", &[(360, 600, "driving"), (645, 1080, "work")]),
            ("2026-12-08", &[(150, 190, "work"), (360, 600, "work")]),
        ])
    }

    #[test]
    fn ferry_interruption_counts_as_rest() {
        let d = interrupted_rest();
        assert!(rules(&check(&d)).contains(&"daily_rest"), "{:?}", check(&d));
        let ferry = [cond("2026-12-08T02:30:00Z", 3), cond("2026-12-08T03:10:00Z", 4)];
        assert!(!rules(&check_with(&d, &ferry)).contains(&"daily_rest"), "{:?}", check_with(&d, &ferry));
    }

    #[test]
    fn out_of_scope_period_is_not_judged() {
        let d = interrupted_rest();
        let oos = [cond("2026-12-07T05:00:00Z", 1), cond("2026-12-08T23:00:00Z", 2)];
        assert!(check_with(&d, &oos).is_empty(), "{:?}", check_with(&d, &oos));
    }

    #[test]
    fn crew_has_30_hours_for_the_daily_rest() {
        // 18 h work, then 9 h rest: too late for a single driver, fine for a crew
        let mut d = days(&[("2026-12-06", &[]), ("2026-12-07", &[(360, 1440, "work")]), ("2026-12-08", &[(540, 600, "work")])]);
        assert!(rules(&check(&d)).contains(&"daily_rest"), "{:?}", check(&d));
        for s in d.iter_mut().flat_map(|x| x.segments.iter_mut()).filter(|s| s.activity != "rest") {
            s.team = true;
        }
        assert!(!rules(&check(&d)).contains(&"daily_rest"), "{:?}", check(&d));
    }

    /// Mondays to Saturdays 06:00-19:00 work (11 h daily rest, 35 h weekly rest); optionally no work on the
    /// Monday of week `no_monday_in`, which makes the weekly rest that starts the Saturday before 59 h.
    fn work_weeks(weeks: i64, no_monday_in: Option<i64>) -> Vec<Day> {
        let start = days_from_civil(2026, 11, 30);
        (0..weeks * 7)
            .map(|i| {
                let works = i % 7 < 6 && !(i % 7 == 0 && no_monday_in == Some(i / 7));
                let seg = |a, b, act| Segment { start_min: a, end_min: b, activity: act, card_present: true, team: false };
                let segments = if works { vec![seg(0, 360, "rest"), seg(360, 1140, "work"), seg(1140, 1440, "rest")] } else { vec![seg(0, 1440, "rest")] };
                let (y, m, d) = civil_from_days(start + i);
                Day { date: format!("{y:04}-{m:02}-{d:02}"), distance_km: 0, segments }
            })
            .collect()
    }

    #[test]
    fn reduced_weekly_rest_needs_compensation() {
        let uncompensated = check(&work_weeks(6, None));
        assert!(uncompensated.iter().any(|x| x.rule == "weekly_rest_not_compensated" && x.at == "2026-11-30 00:00"), "{uncompensated:?}");
        // week 1 has a 59 h weekly rest: 14 h of extra rest, more than the 10 h missing after week 0
        let compensated = check(&work_weeks(6, Some(2)));
        assert!(!compensated.iter().any(|x| x.rule == "weekly_rest_not_compensated" && x.at == "2026-11-30 00:00"), "{compensated:?}");
    }
}

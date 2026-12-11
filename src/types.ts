export type Activity = "rest" | "availability" | "work" | "driving";

export interface Segment {
  start_min: number;
  end_min: number;
  activity: Activity;
  card_present: boolean;
  team: boolean;
}

export interface Day {
  date: string;
  distance_km: number;
  segments: Segment[];
}

export interface VehicleUse {
  registration: string;
  first_use: string;
  last_use: string;
  odometer_begin: number;
  odometer_end: number;
}

export interface Violation {
  rule: string;
  at: string; // UTC "YYYY-MM-DD HH:MM"
  value_min: number;
  limit_min: number;
  severity: "" | "MI" | "SI" | "VSI" | "MSI";
}

/** Infringement categories, Directive 2006/22/EC Annex III. */
export const SEVERITY_TEXT: Record<string, string> = {
  MI: "menší",
  SI: "závažný",
  VSI: "velmi závažný",
  MSI: "nejzávažnější",
};

export interface Driver {
  card_number: string;
  surname: string;
  first_names: string;
  card_expiry: string;
  days: Day[];
  vehicles: VehicleUse[];
  files: string[];
  violations: Violation[];
  last_download: string;
  gaps: Gap[];
  places: Place[];
  conditions: Condition[];
  comparisons: Comparison[];
}

/** Specific condition entered on the card: 1/2 out of scope begin/end, 3/4 ferry or train begin/end. */
export interface Condition {
  time: string;
  kind: number;
}
export const CONDITION_TEXT: Record<number, string> = {
  1: "Mimo působnost: začátek",
  2: "Mimo působnost: konec",
  3: "Trajekt nebo vlak: začátek",
  4: "Trajekt nebo vlak: konec",
};

export interface Comparison {
  registration: string;
  from: string;
  to: string;
  card_driving_min: number;
  vehicle_driving_min: number;
  status: "ok" | "differs" | "not_in_vehicle";
}

export interface Gap {
  from: string;
  to: string;
}

export interface Place {
  time: string;
  begin: boolean;
  country: number;
  odometer: number;
}

/** NationNumeric codes (Annex 1B) as country abbreviations. */
const COUNTRIES = ["", "A", "AL", "AND", "ARM", "AZ", "B", "BG", "BIH", "BY", "CH", "CY", "CZ", "D", "DK", "E", "EST", "F", "FIN", "FL", "FO", "UK", "GE", "GR", "H", "HR", "I", "IRL", "IS", "KZ", "L", "LT", "LV", "M", "MC", "MD", "MK", "N", "NL", "P", "PL", "RO", "RSM", "RUS", "S", "SK", "SLO", "TM", "TR", "UA", "V", "YU", "MNE", "SRB"];
export const countryName = (code: number) => COUNTRIES[code] || `kód ${code}`;

export interface CardSession {
  card_number: string;
  name: string;
  slot: number;
  inserted: string;
  withdrawn: string;
  km_inserted: number;
  km_withdrawn: number;
}

export interface VehicleDay extends Day {
  odometer_midnight: number;
  sessions: CardSession[];
}

export interface VuEvent {
  code: number;
  begin: string;
  end: string;
  card_number: string;
  max_speed: number | null;
}

export interface Calibration {
  purpose: number;
  workshop: string;
  time: string;
  odometer: number | null;
}

export interface Vehicle {
  vin: string;
  registration: string;
  vu_manufacturer: string;
  vu_manufactured: string;
  days: VehicleDay[];
  events: VuEvent[];
  calibrations: Calibration[];
  files: string[];
  last_download: string;
  gaps: Gap[];
}

export interface FolderData {
  drivers: Driver[];
  vehicles: Vehicle[];
  errors: string[];
}

export const ACTIVITY_LABEL: Record<Activity, string> = {
  driving: "Řízení",
  work: "Práce",
  availability: "Pohotovost",
  rest: "Odpočinek",
};

export const ACTIVITY_ORDER: Activity[] = ["driving", "work", "availability", "rest"];

export const VIOLATION_TEXT: Record<string, string> = {
  continuous_driving: "Nepřetržité řízení bez přestávky 45 min",
  daily_driving: "Denní doba řízení nad 10 h",
  daily_driving_extensions: "Více než 2 prodloužení na 10 h v týdnu",
  weekly_driving: "Týdenní doba řízení nad 56 h",
  biweekly_driving: "Řízení za 2 týdny nad 90 h",
  daily_rest: "Denní odpočinek kratší než 9 h",
  reduced_daily_rests: "Více než 3 zkrácené denní odpočinky",
  weekly_rest_late: "Týdenní odpočinek později než po 6 dnech",
  reduced_weekly_rests: "Ve 2 týdnech chybí běžný týdenní odpočinek 45 h",
  weekly_rest_not_compensated: "Zkrácený týdenní odpočinek nebyl do 3 týdnů vyrovnán",
};

/** Count-type rules carry a number of occurrences, not minutes. */
export const COUNT_RULES = new Set(["daily_driving_extensions", "reduced_daily_rests"]);

const EVENT_TEXT: Record<number, string> = {
  1: "Vložení neplatné karty",
  2: "Konflikt karet",
  3: "Překrytí času",
  4: "Řízení bez vhodné karty",
  5: "Vložení karty během jízdy",
  6: "Poslední relace karty nebyla správně ukončena",
  7: "Překročení rychlosti",
  8: "Přerušení napájení",
  9: "Chyba údajů o pohybu",
};

export function eventText(code: number): string {
  if (EVENT_TEXT[code]) return EVENT_TEXT[code];
  if (code >= 0x30 && code < 0x40) return "Porucha tachografu";
  if (code >= 0x40 && code < 0x50) return "Porucha karty";
  return `Událost (kód ${code})`;
}

export const CALIBRATION_TEXT: Record<number, string> = {
  1: "Aktivace",
  2: "První instalace",
  3: "Instalace",
  4: "Pravidelná prohlídka",
};

export function minutesOf(day: Day | undefined, activity: Activity, cardOnly = false): number {
  if (!day) return 0;
  return day.segments
    .filter((s) => s.activity === activity && (s.card_present || !cardOnly))
    .reduce((sum, s) => sum + s.end_min - s.start_min, 0);
}

export function fmtMin(m: number): string {
  return `${Math.floor(m / 60)}:${String(m % 60).padStart(2, "0")}`;
}

export function fmtDate(iso: string): string {
  if (!iso) return "";
  const [y, mo, d] = iso.slice(0, 10).split("-");
  return `${Number(d)}. ${Number(mo)}. ${y}`;
}

const pad = (n: number) => String(n).padStart(2, "0");
const localKey = (t: Date) => `${t.getFullYear()}-${pad(t.getMonth() + 1)}-${pad(t.getDate())}`;

/** Formats a UTC timestamp ("2026-12-07T10:05:00Z" or "2026-12-07 10:05") in UTC or local time. */
export function fmtTime(ts: string, local: boolean): string {
  if (!ts) return "";
  const iso = ts.includes("T") ? ts : ts.replace(" ", "T") + ":00Z";
  const t = new Date(iso);
  if (isNaN(t.getTime())) return ts;
  if (!local) return `${fmtDate(iso)} ${iso.slice(11, 16)}`;
  return `${t.getDate()}. ${t.getMonth() + 1}. ${t.getFullYear()} ${pad(t.getHours())}:${pad(t.getMinutes())}`;
}

/** Date (YYYY-MM-DD) of a UTC timestamp in UTC or local time. */
export function dateOf(ts: string, local: boolean): string {
  const iso = ts.includes("T") ? ts : ts.replace(" ", "T") + ":00Z";
  return local ? localKey(new Date(iso)) : iso.slice(0, 10);
}

/**
 * Re-cuts UTC days into local calendar days.
 * shortcut: a 23 h / 25 h DST day is cut at local midnight but drawn on a 24 h axis; fine for viewing.
 */
export function toLocalDays<T extends Day>(days: T[]): T[] {
  const out = new Map<string, T>();
  for (const d of days) {
    const base = Date.UTC(+d.date.slice(0, 4), +d.date.slice(5, 7) - 1, +d.date.slice(8, 10));
    const local = out.get(d.date);
    // keep the non-segment fields (km, sessions) on the same calendar date
    if (!local) out.set(d.date, { ...d, segments: [] });
    else Object.assign(local, { ...d, segments: local.segments });
    for (const s of d.segments) {
      let t = base + s.start_min * 60000;
      const end = base + s.end_min * 60000;
      while (t < end) {
        const lt = new Date(t);
        const midnight = new Date(lt.getFullYear(), lt.getMonth(), lt.getDate()).getTime();
        const next = new Date(lt.getFullYear(), lt.getMonth(), lt.getDate() + 1).getTime();
        const cut = Math.min(end, next);
        const key = localKey(lt);
        if (!out.has(key)) out.set(key, { ...d, date: key, distance_km: 0, segments: [], sessions: [] } as T);
        out.get(key)!.segments.push({
          ...s,
          start_min: Math.round((t - midnight) / 60000),
          end_min: Math.min(1440, Math.round((cut - midnight) / 60000)),
        });
        t = cut;
      }
    }
  }
  return [...out.values()]
    .map((d) => ({ ...d, segments: d.segments.sort((a, b) => a.start_min - b.start_min) }))
    .sort((a, b) => a.date.localeCompare(b.date));
}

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

export interface Driver {
  card_number: string;
  surname: string;
  first_names: string;
  card_expiry: string;
  days: Day[];
  vehicles: VehicleUse[];
  files: string[];
}

export interface FolderData {
  drivers: Driver[];
  vehicle_files: string[];
  errors: string[];
}

export const ACTIVITY_LABEL: Record<Activity, string> = {
  driving: "Řízení",
  work: "Práce",
  availability: "Pohotovost",
  rest: "Odpočinek",
};

export const ACTIVITY_ORDER: Activity[] = ["driving", "work", "availability", "rest"];

export function minutesOf(day: Day | undefined, activity: Activity): number {
  if (!day) return 0;
  return day.segments
    .filter((s) => s.activity === activity && s.card_present)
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

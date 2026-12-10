import { invoke } from "@tauri-apps/api/core";
import { save } from "@tauri-apps/plugin-dialog";
import {
  CALIBRATION_TEXT, COUNT_RULES, Day, SEVERITY_TEXT, Driver, VIOLATION_TEXT, Vehicle, countryName, eventText, fmtTime, minutesOf,
} from "./types";

type Cell = string | number;
interface Sheet { name: string; rows: Cell[][] }

const hours = (min: number) => Math.round((min / 60) * 100) / 100;

function daySheet(days: Day[]): Sheet {
  return {
    name: "Dny",
    rows: [
      ["Datum", "Řízení (h)", "Práce (h)", "Pohotovost (h)", "Odpočinek (h)", "Km"],
      ...days.map((d) => [
        d.date,
        hours(minutesOf(d, "driving")),
        hours(minutesOf(d, "work")),
        hours(minutesOf(d, "availability")),
        hours(minutesOf(d, "rest")),
        d.distance_km,
      ]),
    ],
  };
}

/** Sheets for the selected driver or vehicle; `days` are the days as shown (local or UTC). */
export function buildSheets(driver: Driver | undefined, vehicle: Vehicle | undefined, days: Day[], local: boolean): Sheet[] {
  const sheets = [daySheet(days)];
  if (driver) {
    sheets.push({
      name: "Přestupky",
      rows: [
        ["Kdy", "Pravidlo", "Vážnost", "Skutečnost", "Limit"],
        ...driver.violations.map((v) => {
          const head = [fmtTime(v.at, local), VIOLATION_TEXT[v.rule] ?? v.rule, v.severity ? `${v.severity} (${SEVERITY_TEXT[v.severity]})` : ""];
          return COUNT_RULES.has(v.rule) ? [...head, v.value_min, v.limit_min] : [...head, hours(v.value_min), hours(v.limit_min)];
        }),
      ],
    });
    sheets.push({
      name: "Vozidla",
      rows: [
        ["SPZ", "Od", "Do", "Km"],
        ...driver.vehicles.map((v) => [v.registration, fmtTime(v.first_use, local), fmtTime(v.last_use, local), Math.max(0, v.odometer_end - v.odometer_begin)]),
      ],
    });
    sheets.push({
      name: "Místa",
      rows: [
        ["Čas", "Směna", "Stát", "Stav km"],
        ...driver.places.map((p) => [fmtTime(p.time, local), p.begin ? "začátek" : "konec", countryName(p.country), p.odometer]),
      ],
    });
  }
  if (vehicle) {
    sheets.push({
      name: "Události",
      rows: [
        ["Začátek", "Konec", "Událost", "Karta", "Max. rychlost (km/h)"],
        ...vehicle.events.map((e) => [fmtTime(e.begin, local), fmtTime(e.end, local), eventText(e.code), e.card_number, e.max_speed ?? ""]),
      ],
    });
    sheets.push({
      name: "Kalibrace",
      rows: [
        ["Datum", "Účel", "Dílna", "Stav km"],
        ...vehicle.calibrations.map((c) => [fmtTime(c.time, local), CALIBRATION_TEXT[c.purpose] ?? c.purpose, c.workshop, c.odometer ?? ""]),
      ],
    });
  }
  return sheets;
}

/** Asks where to save and writes an .xlsx file. Returns false when the user cancelled. */
export async function exportXlsx(fileName: string, sheets: Sheet[]): Promise<boolean> {
  const path = await save({ defaultPath: `${fileName}.xlsx`, filters: [{ name: "Excel", extensions: ["xlsx"] }] });
  if (!path) return false;
  await invoke("export_xlsx", { path, sheets });
  return true;
}

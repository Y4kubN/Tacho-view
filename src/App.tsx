import { useEffect, useMemo, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { open } from "@tauri-apps/plugin-dialog";
import { check, Update } from "@tauri-apps/plugin-updater";
import { relaunch } from "@tauri-apps/plugin-process";
import DayTimeline from "./components/DayTimeline";
import MonthBars, { MONTHS } from "./components/MonthBars";
import MonthCalendar from "./components/MonthCalendar";
import Fleet from "./components/Fleet";
import Notices from "./components/Notices";
import { buildSheets, exportXlsx } from "./export";
import {
  ACTIVITY_LABEL,
  ACTIVITY_ORDER,
  CALIBRATION_TEXT,
  CONDITION_TEXT,
  COUNT_RULES,
  Day,
  Driver,
  SEVERITY_TEXT,
  FolderData,
  VIOLATION_TEXT,
  VehicleDay,
  countryName,
  dateOf,
  eventText,
  fmtDate,
  fmtMin,
  fmtTime,
  minutesOf,
  toLocalDays,
} from "./types";

type Mode = "all" | "driver" | "vehicle";
type View = "overview" | "calendar" | "day" | "stats" | "violations" | "vehicles" | "places" | "events" | "report" | "compare";

const VIEWS: Record<Mode, [View, string][]> = {
  driver: [["overview", "Přehled"], ["calendar", "Kalendář"], ["day", "Den"], ["stats", "Statistiky"], ["violations", "Přestupky"], ["vehicles", "Použitá vozidla"], ["places", "Místa"], ["report", "Měsíční zpráva"], ["compare", "Karta × vozidlo"]],
  all: [],
  vehicle: [["overview", "Přehled"], ["calendar", "Kalendář"], ["day", "Den"], ["stats", "Statistiky"], ["events", "Události"]],
};

const inTauri = "__TAURI_INTERNALS__" in window;
// new files on the NAS are picked up by re-reading the folder; parsed files come from the cache, so this is cheap
// shortcut: polls instead of file-system events (SMB shares often do not deliver them)
const REFRESH_MS = 5 * 60 * 1000;

async function loadFolder(path: string): Promise<FolderData> {
  if (inTauri) return invoke<FolderData>("load_folder", { path });
  // Browser-only UI development: serve a FolderData JSON as public/dev-data.json (git-ignored).
  return (await fetch("/dev-data.json")).json();
}

function shiftMonth(month: string, delta: number): string {
  const [y, m] = month.split("-").map(Number);
  return new Date(Date.UTC(y, m - 1 + delta, 1)).toISOString().slice(0, 7);
}

export default function App() {
  const [folder, setFolder] = useState(localStorage.getItem("folder") ?? "");
  const [local, setLocal] = useState(localStorage.getItem("utc") !== "1");
  const [data, setData] = useState<FolderData | null>(null);
  const [loading, setLoading] = useState(false);
  const [error, setError] = useState("");
  const [mode, setMode] = useState<Mode>("driver");
  const [selected, setSelected] = useState("");
  const [view, setView] = useState<View>("overview");
  const [month, setMonth] = useState("");
  const [date, setDate] = useState("");
  const [year, setYear] = useState("");
  const [update, setUpdate] = useState<Update | null>(null);
  const [updating, setUpdating] = useState(false);
  // infringements the user marked as not to be judged (e.g. a case the rules do not model); kept per computer
  const [ignored, setIgnored] = useState<Set<string>>(new Set(JSON.parse(localStorage.getItem("ignored") ?? "[]")));
  const vkey = (card: string, v: { rule: string; at: string }) => `${card}|${v.rule}|${v.at}`;
  function toggleIgnored(key: string) {
    const next = new Set(ignored);
    if (!next.delete(key)) next.add(key);
    localStorage.setItem("ignored", JSON.stringify([...next]));
    setIgnored(next);
  }

  async function reload(path = folder, quiet = false) {
    if (!path) return;
    if (!quiet) setLoading(true);
    setError("");
    try {
      setData(await loadFolder(path));
    } catch (e) {
      setError(String(e));
    } finally {
      if (!quiet) setLoading(false);
    }
  }

  useEffect(() => {
    reload();
    if (inTauri) check().then(setUpdate).catch(() => {}); // offline or no release yet: no banner
  }, []);

  useEffect(() => {
    const refresh = () => reload(folder, true);
    const timer = setInterval(refresh, REFRESH_MS);
    window.addEventListener("focus", refresh);
    return () => {
      clearInterval(timer);
      window.removeEventListener("focus", refresh);
    };
  }, [folder]);

  async function installUpdate() {
    if (!update) return;
    setUpdating(true);
    try {
      await update.downloadAndInstall();
      await relaunch();
    } catch (e) {
      setError(`Aktualizace se nepodařila: ${e}`);
      setUpdating(false);
    }
  }

  async function pickFolder() {
    const picked = await open({ directory: true, title: "Složka se soubory .ddd" });
    if (typeof picked !== "string") return;
    localStorage.setItem("folder", picked);
    setFolder(picked);
    reload(picked);
  }

  function select(m: Mode, id: string) {
    setMode(m);
    setSelected(id);
    setMonth("");
    setDate("");
    if (!VIEWS[m].some(([v]) => v === view)) setView("overview");
  }

  const driver = mode === "driver" ? data?.drivers.find((d) => d.card_number === selected) ?? data?.drivers[0] : undefined;
  const vehicle = mode === "vehicle" ? data?.vehicles.find((v) => v.vin === selected) ?? data?.vehicles[0] : undefined;
  const rawDays: Day[] = driver?.days ?? vehicle?.days ?? [];
  const dayList = useMemo(() => (local ? toLocalDays(rawDays) : rawDays), [rawDays, local]);
  const days = useMemo(() => new Map(dayList.map((d) => [d.date, d] as [string, Day])), [dayList]);
  const active = useMemo(
    () => (driver?.violations ?? []).filter((v) => !ignored.has(vkey(driver!.card_number, v))),
    [driver, ignored],
  );
  const activeCount = (d: Driver) => d.violations.filter((v) => !ignored.has(vkey(d.card_number, v))).length;
  const violationDates = useMemo(() => new Set(active.map((v) => dateOf(v.at, local))), [active, local]);

  // open on the last day with any activity, not the stub left over from the UTC-to-local cut
  const lastDate = (dayList.findLast((d) => d.segments.some((s) => s.activity !== "rest")) ?? dayList.at(-1))?.date ?? "";
  const shownMonth = month || lastDate.slice(0, 7);
  const shownDate = date || lastDate;
  const day = days.get(shownDate);

  function stepDay(delta: number) {
    const i = dayList.findIndex((d) => d.date === shownDate);
    const next = dayList[i + delta];
    if (next) setDate(next.date);
  }

  function openDay(d: string) {
    setDate(d);
    setMonth(d.slice(0, 7));
    setView("day");
  }

  const years = [...new Set(dayList.map((d) => d.date.slice(0, 4)))];
  const shownYear = year || lastDate.slice(0, 4);
  const monthly = Array.from({ length: 12 }, (_, i) => {
    const key = `${shownYear}-${String(i + 1).padStart(2, "0")}`;
    const ds = dayList.filter((d) => d.date.startsWith(key));
    return {
      driving: ds.reduce((s, d) => s + minutesOf(d, "driving"), 0),
      work: ds.reduce((s, d) => s + minutesOf(d, "work"), 0),
      km: ds.reduce((s, d) => s + d.distance_km, 0),
      violations: active.filter((v) => dateOf(v.at, local).startsWith(key)).length,
    };
  });

  async function exportExcel() {
    const name = driver ? `${driver.surname} ${driver.first_names}` : vehicle?.registration || vehicle?.vin || "data";
    try {
      await exportXlsx(name.trim(), buildSheets(driver && { ...driver, violations: active }, vehicle, dayList, local));
    } catch (e) {
      setError(`Export se nepodařil: ${e}`);
    }
  }

  const hasAny = !!data && (data.drivers.length > 0 || data.vehicles.length > 0);
  const current = mode === "driver" ? driver?.card_number : mode === "vehicle" ? vehicle?.vin : "";

  return (
    <div className="app">
      <header>
        <strong>Tacho Viewer</strong> <small className="version">{__APP_VERSION__}</small>
        <button onClick={pickFolder}>Vybrat složku</button>
        <button onClick={() => reload()} disabled={!folder || loading}>
          {loading ? "Načítám…" : "Znovu načíst"}
        </button>
        <span className="folder" title={folder}>{folder || "Není vybraná žádná složka"}</span>
        {hasAny && (
          <select
            value={`${mode}:${current ?? ""}`}
            onChange={(e) => {
              const [m, id] = e.target.value.split(/:(.*)/s);
              select(m as Mode, id);
            }}
          >
            <option value="all:">Přehled všech</option>
            {data!.drivers.length > 0 && (
              <optgroup label="Řidiči">
                {data!.drivers.map((d) => (
                  <option key={d.card_number} value={`driver:${d.card_number}`}>
                    {d.first_names} {d.surname}
                  </option>
                ))}
              </optgroup>
            )}
            {data!.vehicles.length > 0 && (
              <optgroup label="Vozidla">
                {data!.vehicles.map((v) => (
                  <option key={v.vin} value={`vehicle:${v.vin}`}>
                    {v.registration || v.vin}
                  </option>
                ))}
              </optgroup>
            )}
          </select>
        )}
        <select
          value={local ? "local" : "utc"}
          onChange={(e) => {
            const l = e.target.value === "local";
            localStorage.setItem("utc", l ? "0" : "1");
            setLocal(l);
            setDate("");
          }}
          title="Časové pásmo"
        >
          <option value="local">Místní čas</option>
          <option value="utc">UTC</option>
        </select>
      </header>

      {update && (
        <div className="update">
          Je k dispozici verze {update.version}.
          <button onClick={installUpdate} disabled={updating}>{updating ? "Aktualizuji…" : "Aktualizovat"}</button>
        </div>
      )}

      {error && <p className="error">{error}</p>}

      <h2 className="print-only">
        {driver ? `${driver.first_names} ${driver.surname}` : vehicle?.registration} · {VIEWS[mode].find(([v]) => v === view)?.[1]}
      </h2>

      {(driver || vehicle) && (
        <nav>
          {VIEWS[mode].map(([v, label]) => (
            <button key={v} className={view === v ? "active" : ""} onClick={() => setView(v)}>
              {label}
              {v === "violations" && driver && active.length > 0 && ` (${active.length})`}
            </button>
          ))}
          <span className="spacer" />
          {inTauri && <button onClick={exportExcel} title="Uloží všechna data vybraného řidiče nebo vozidla">Export do Excelu</button>}
          <button onClick={() => window.print()} title="Vytiskne zobrazenou stránku, v tiskovém okně jde zvolit Uložit jako PDF">Tisk / PDF</button>
        </nav>
      )}

      {mode === "all" && hasAny && (
        <Fleet drivers={data!.drivers} vehicles={data!.vehicles} activeCount={activeCount} onPick={(m, id) => { select(m, id); setView("overview"); }} />
      )}

      {driver && view === "report" && (
        <section className="report">
          <div className="toolbar">
            <button onClick={() => setMonth(shiftMonth(shownMonth, -1))}>‹</button>
            <strong>{shownMonth.slice(5)}/{shownMonth.slice(0, 4)}</strong>
            <button onClick={() => setMonth(shiftMonth(shownMonth, 1))}>›</button>
          </div>
          <h3 className="print-only">Měsíční zpráva {shownMonth.slice(5)}/{shownMonth.slice(0, 4)}: {driver.first_names} {driver.surname}, karta {driver.card_number}</h3>
          {(() => {
            const ds = dayList.filter((d) => d.date.startsWith(shownMonth));
            const sum = (a: "driving" | "work" | "availability") => ds.reduce((t, d) => t + minutesOf(d, a), 0);
            const vs = active.filter((v) => dateOf(v.at, local).startsWith(shownMonth));
            return (
              <>
                <table className="list">
                  <thead><tr><th>Den</th><th>Řízení</th><th>Práce</th><th>Pohotovost</th><th>Km</th></tr></thead>
                  <tbody>
                    {ds.map((d) => (
                      <tr key={d.date}>
                        <td>{fmtDate(d.date)}</td>
                        <td>{fmtMin(minutesOf(d, "driving"))}</td>
                        <td>{fmtMin(minutesOf(d, "work"))}</td>
                        <td>{fmtMin(minutesOf(d, "availability"))}</td>
                        <td>{d.distance_km}</td>
                      </tr>
                    ))}
                    <tr><th>Celkem</th><th>{fmtMin(sum("driving"))}</th><th>{fmtMin(sum("work"))}</th><th>{fmtMin(sum("availability"))}</th><th>{ds.reduce((t, d) => t + d.distance_km, 0)}</th></tr>
                  </tbody>
                </table>
                <h3>Přestupky v měsíci</h3>
                {vs.length === 0 ? <p>Žádné.</p> : (
                  <ul>{vs.map((v, i) => <li key={i}>{fmtTime(v.at, local)}: {VIOLATION_TEXT[v.rule] ?? v.rule}{v.severity && ` (${v.severity})`}</li>)}</ul>
                )}
                <p className="note">Informativní přehled z dat na kartě, nenahrazuje oficiální výstup z analytického programu. Tacho Viewer {__APP_VERSION__}.</p>
              </>
            );
          })()}
        </section>
      )}

      {driver && view === "compare" && (
        <section>
          <p className="note">
            Porovnání doby řízení zapsané na kartě s řidičským slotem tachografu vozidla (tolerance 5 min). Porovnávají
            se jen období, za která máš stažená data karty i vozidla.
          </p>
          {driver.comparisons.length === 0 ? <p>Žádná společná období karty a vozidla.</p> : (
            <table className="list">
              <thead><tr><th>SPZ</th><th>Od</th><th>Do</th><th>Řízení na kartě</th><th>Řízení ve vozidle</th><th>Výsledek</th></tr></thead>
              <tbody>
                {driver.comparisons.map((c, i) => (
                  <tr key={i}>
                    <td>{c.registration}</td>
                    <td>{fmtTime(c.from, local)}</td>
                    <td>{fmtTime(c.to, local)}</td>
                    <td>{fmtMin(c.card_driving_min)}</td>
                    <td>{fmtMin(c.vehicle_driving_min)}</td>
                    <td className={c.status === "ok" ? "" : "warn"}>{c.status === "ok" ? "souhlasí" : c.status === "differs" ? "liší se" : "karta ve vozidle není zaznamenána"}</td>
                  </tr>
                ))}
              </tbody>
            </table>
          )}
        </section>
      )}

      {driver && view === "overview" && (
        <section className="overview">
          <Notices lastDownload={driver.last_download} downloadEveryDays={28} cardExpiry={driver.card_expiry} gaps={driver.gaps} />
          <div className="cards">
            <div><span>Řidič</span>{driver.first_names} {driver.surname}</div>
            <div><span>Číslo karty</span>{driver.card_number}</div>
            <div><span>Platnost karty do</span>{fmtDate(driver.card_expiry)}</div>
            <div><span>Data od – do</span>{fmtDate(dayList[0]?.date)} – {fmtDate(lastDate)}</div>
            <div><span>Dny se záznamem</span>{driver.days.length}</div>
            <div><span>Ujeto celkem</span>{driver.days.reduce((s, d) => s + d.distance_km, 0)} km</div>
            <div>
              <span>Přestupky</span>
              {active.length}
              {active.length > 0 && (
                <small className="note">
                  {(["MSI", "VSI", "SI", "MI"] as const)
                    .map((s) => [s, active.filter((v) => v.severity === s).length] as const)
                    .filter(([, n]) => n > 0)
                    .map(([s, n]) => `${n}× ${SEVERITY_TEXT[s]}`)
                    .join(", ")}
                </small>
              )}
            </div>
          </div>
          <h3>Načtené soubory karty ({driver.files.length})</h3>
          <ul>{driver.files.map((f) => <li key={f}>{f}</li>)}</ul>
        </section>
      )}

      {vehicle && view === "overview" && (
        <section className="overview">
          <Notices lastDownload={vehicle.last_download} downloadEveryDays={90} gaps={vehicle.gaps} />
          <div className="cards">
            <div><span>SPZ</span>{vehicle.registration}</div>
            <div><span>VIN</span>{vehicle.vin}</div>
            <div><span>Tachograf</span>{vehicle.vu_manufacturer}</div>
            <div><span>Vyroben</span>{fmtDate(vehicle.vu_manufactured)}</div>
            <div><span>Data od – do</span>{fmtDate(dayList[0]?.date)} – {fmtDate(lastDate)}</div>
            <div><span>Najeto v datech</span>{Math.max(0, (vehicle.days.at(-1)?.odometer_midnight ?? 0) - (vehicle.days[0]?.odometer_midnight ?? 0))} km</div>
            <div><span>Události a poruchy</span>{vehicle.events.length}</div>
          </div>
          <h3>Kalibrace</h3>
          <table className="list">
            <thead><tr><th>Datum</th><th>Účel</th><th>Dílna</th><th>Stav km</th></tr></thead>
            <tbody>
              {vehicle.calibrations.map((c, i) => (
                <tr key={i}>
                  <td>{fmtTime(c.time, local)}</td>
                  <td>{CALIBRATION_TEXT[c.purpose] ?? c.purpose}</td>
                  <td>{c.workshop}</td>
                  <td>{c.odometer ?? ""}</td>
                </tr>
              ))}
            </tbody>
          </table>
          <h3>Načtené soubory vozidla ({vehicle.files.length})</h3>
          <ul>{vehicle.files.map((f) => <li key={f}>{f}</li>)}</ul>
        </section>
      )}

      {(driver || vehicle) && view === "calendar" && (
        <section>
          <div className="toolbar">
            <button onClick={() => setMonth(shiftMonth(shownMonth, -1))}>‹</button>
            <strong>{shownMonth.slice(5)}/{shownMonth.slice(0, 4)}</strong>
            <button onClick={() => setMonth(shiftMonth(shownMonth, 1))}>›</button>
          </div>
          <MonthCalendar month={shownMonth} days={days} onPick={openDay} marked={violationDates} />
        </section>
      )}

      {(driver || vehicle) && view === "day" && (
        <section>
          <div className="toolbar">
            <button onClick={() => stepDay(-1)}>‹</button>
            <strong>{fmtDate(shownDate)}</strong>
            <button onClick={() => stepDay(1)}>›</button>
            {day && driver && <span>{day.distance_km} km</span>}
            {vehicle && <span className="note">Řidičský slot tachografu</span>}
          </div>
          {day ? (
            <>
              <DayTimeline day={day} />
              <div className="totals">
                {ACTIVITY_ORDER.map((a) => (
                  <div key={a} className={`total ${a}`}>
                    <span>{ACTIVITY_LABEL[a]}</span>
                    {fmtMin(minutesOf(day, a))} h
                  </div>
                ))}
              </div>
              {driver && active.filter((v) => dateOf(v.at, local) === shownDate).map((v, i) => (
                <p key={i} className="error">● {VIOLATION_TEXT[v.rule] ?? v.rule}</p>
              ))}
              {vehicle && (day as VehicleDay).sessions?.length > 0 && (
                <>
                  <h3>Karty vložené do vozidla</h3>
                  <table className="list">
                    <thead><tr><th>Řidič</th><th>Slot</th><th>Vložena</th><th>Vytažena</th><th>Km</th></tr></thead>
                    <tbody>
                      {(day as VehicleDay).sessions.map((s, i) => (
                        <tr key={i}>
                          <td>{s.name || s.card_number}</td>
                          <td>{s.slot === 0 ? "řidič" : "spolujezdec"}</td>
                          <td>{fmtTime(s.inserted, local)}</td>
                          <td>{fmtTime(s.withdrawn, local)}</td>
                          <td>{Math.max(0, s.km_withdrawn - s.km_inserted)}</td>
                        </tr>
                      ))}
                    </tbody>
                  </table>
                </>
              )}
              <table className="list">
                <thead><tr><th>Od</th><th>Do</th><th>Činnost</th><th>Délka</th><th>Karta</th></tr></thead>
                <tbody>
                  {day.segments.map((s, i) => (
                    <tr key={i}>
                      <td>{fmtMin(s.start_min)}</td>
                      <td>{fmtMin(s.end_min)}</td>
                      <td>{ACTIVITY_LABEL[s.activity]}{s.team && s.card_present ? " (posádka)" : ""}</td>
                      <td>{fmtMin(s.end_min - s.start_min)}</td>
                      <td>{s.card_present ? "vložena" : "nevložena"}</td>
                    </tr>
                  ))}
                </tbody>
              </table>
            </>
          ) : (
            <p>Pro tento den není záznam.</p>
          )}
        </section>
      )}

      {(driver || vehicle) && view === "stats" && (
        <section>
          <div className="toolbar">
            <select value={shownYear} onChange={(e) => setYear(e.target.value)} title="Rok">
              {years.map((y) => <option key={y}>{y}</option>)}
            </select>
            <span>
              Za rok: řízení {fmtMin(monthly.reduce((s, m) => s + m.driving, 0))} h, {monthly.reduce((s, m) => s + m.km, 0)} km
            </span>
          </div>
          <MonthBars title={`Doba řízení po měsících (h), ${shownYear}`} values={monthly.map((m) => m.driving / 60)} unit="h" />
          <MonthBars title={`Ujeté kilometry po měsících, ${shownYear}`} values={monthly.map((m) => m.km)} unit="km" />
          <table className="list">
            <thead>
              <tr><th>Měsíc</th><th>Řízení</th><th>Práce</th><th>Km</th>{driver && <th>Přestupky</th>}</tr>
            </thead>
            <tbody>
              {monthly.map((m, i) => (
                <tr key={i}>
                  <td>{MONTHS[i]}</td>
                  <td>{fmtMin(m.driving)} h</td>
                  <td>{fmtMin(m.work)} h</td>
                  <td>{m.km}</td>
                  {driver && <td>{m.violations || ""}</td>}
                </tr>
              ))}
            </tbody>
          </table>
        </section>
      )}

      {driver && view === "places" && (
        <section>
          <p className="note">Začátky a konce směn, jak je řidič zadal do tachografu.</p>
          <table className="list">
            <thead><tr><th>Čas</th><th>Směna</th><th>Stát</th><th>Stav km</th></tr></thead>
            <tbody>
              {driver.places.map((p, i) => (
                <tr key={i}>
                  <td>{fmtTime(p.time, local)}</td>
                  <td>{p.begin ? "začátek" : "konec"}</td>
                  <td>{countryName(p.country)}</td>
                  <td>{p.odometer}</td>
                </tr>
              ))}
            </tbody>
          </table>
        </section>
      )}

      {driver && view === "violations" && (
        <section>
          <p className="note">
            Informativní výpočet podle nařízení (ES) 561/2006. Zohledňuje trajekt nebo vlak a „mimo působnost“ zadané
            na kartě, posádku dvou řidičů a vyrovnání zkráceného týdenního odpočinku. Nezná ostatní výjimky podle
            čl. 12 ani omezení počtu přerušení; dny bez záznamu na kartě se počítají jako odpočinek. Vážnost podle
            přílohy III směrnice 2006/22/ES v znění 2024/846 (MI menší, SI závažný, VSI velmi závažný, MSI nejzávažnější;
            zatím se hodnotí jen řízení, přestávky, denní odpočinek a pozdní týdenní odpočinek). Přestupek, který
            považuješ za chybný výpočet, můžeš zaškrtnutím vyřadit; vyřazení se pamatuje jen v tomto počítači.
          </p>
          {driver.conditions.length > 0 && (
            <p className="note">
              Zadáno na kartě: {driver.conditions.map((c) => `${CONDITION_TEXT[c.kind]} ${fmtTime(c.time, local)}`).join("; ")}
            </p>
          )}
          {driver.violations.length === 0 ? (
            <p>Žádné přestupky.</p>
          ) : (
            <table className="list">
              <thead><tr><th>Kdy</th><th>Pravidlo</th><th>Vážnost</th><th>Skutečnost</th><th>Limit</th><th></th><th>Nepočítat</th></tr></thead>
              <tbody>
                {driver.violations.map((v, i) => (
                  <tr key={i} className={ignored.has(vkey(driver.card_number, v)) ? "ignored" : ""}>
                    <td>{fmtTime(v.at, local)}</td>
                    <td>{VIOLATION_TEXT[v.rule] ?? v.rule}</td>
                    <td>{v.severity && <span className={`sev ${v.severity}`} title={SEVERITY_TEXT[v.severity]}>{v.severity} · {SEVERITY_TEXT[v.severity]}</span>}</td>
                    <td>{COUNT_RULES.has(v.rule) ? `${v.value_min}×` : v.value_min > 0 ? `${fmtMin(v.value_min)} h` : ""}</td>
                    <td>{COUNT_RULES.has(v.rule) ? `${v.limit_min}×` : `${fmtMin(v.limit_min)} h`}</td>
                    <td><button onClick={() => openDay(dateOf(v.at, local))}>Ukázat den</button></td>
                    <td><input type="checkbox" checked={ignored.has(vkey(driver.card_number, v))} onChange={() => toggleIgnored(vkey(driver.card_number, v))} /></td>
                  </tr>
                ))}
              </tbody>
            </table>
          )}
        </section>
      )}

      {driver && view === "vehicles" && (
        <section>
          <table className="list">
            <thead><tr><th>SPZ</th><th>Od</th><th>Do</th><th>Km</th></tr></thead>
            <tbody>
              {driver.vehicles.map((v, i) => (
                <tr key={i}>
                  <td>{v.registration}</td>
                  <td>{fmtTime(v.first_use, local)}</td>
                  <td>{fmtTime(v.last_use, local)}</td>
                  <td>{Math.max(0, v.odometer_end - v.odometer_begin)}</td>
                </tr>
              ))}
            </tbody>
          </table>
        </section>
      )}

      {vehicle && view === "events" && (
        <section>
          <table className="list">
            <thead><tr><th>Začátek</th><th>Konec</th><th>Událost</th><th>Karta</th><th>Max. rychlost</th></tr></thead>
            <tbody>
              {vehicle.events.map((e, i) => (
                <tr key={i}>
                  <td>{fmtTime(e.begin, local)}</td>
                  <td>{fmtTime(e.end, local)}</td>
                  <td>{eventText(e.code)}</td>
                  <td>{e.card_number}</td>
                  <td>{e.max_speed != null ? `${e.max_speed} km/h` : ""}</td>
                </tr>
              ))}
            </tbody>
          </table>
        </section>
      )}

      {data && data.errors.length > 0 && view === "overview" && (
        <>
          <h3>Soubory, které se nepodařilo přečíst</h3>
          <ul className="error">{data.errors.map((e) => <li key={e}>{e}</li>)}</ul>
        </>
      )}

      {data && !hasAny && <p>Ve složce nejsou žádné soubory .ddd.</p>}
    </div>
  );
}

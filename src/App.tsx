import { useEffect, useMemo, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { open } from "@tauri-apps/plugin-dialog";
import DayTimeline from "./components/DayTimeline";
import MonthCalendar from "./components/MonthCalendar";
import { ACTIVITY_LABEL, ACTIVITY_ORDER, Day, FolderData, fmtDate, fmtMin, minutesOf } from "./types";

type View = "overview" | "calendar" | "day" | "vehicles";

async function loadFolder(path: string): Promise<FolderData> {
  if ("__TAURI_INTERNALS__" in window) return invoke<FolderData>("load_folder", { path });
  // Browser-only UI development: serve a FolderData JSON as public/dev-data.json (git-ignored).
  return (await fetch("/dev-data.json")).json();
}

function shiftMonth(month: string, delta: number): string {
  const [y, m] = month.split("-").map(Number);
  const d = new Date(Date.UTC(y, m - 1 + delta, 1));
  return d.toISOString().slice(0, 7);
}

export default function App() {
  const [folder, setFolder] = useState(localStorage.getItem("folder") ?? "");
  const [data, setData] = useState<FolderData | null>(null);
  const [loading, setLoading] = useState(false);
  const [error, setError] = useState("");
  const [card, setCard] = useState("");
  const [view, setView] = useState<View>("overview");
  const [month, setMonth] = useState("");
  const [date, setDate] = useState("");

  async function reload(path = folder) {
    if (!path) return;
    setLoading(true);
    setError("");
    try {
      const d = await loadFolder(path);
      setData(d);
      if (!d.drivers.some((x) => x.card_number === card)) setCard(d.drivers[0]?.card_number ?? "");
    } catch (e) {
      setError(String(e));
    } finally {
      setLoading(false);
    }
  }

  useEffect(() => {
    reload();
  }, []);

  async function pickFolder() {
    const picked = await open({ directory: true, title: "Složka se soubory .ddd" });
    if (typeof picked !== "string") return;
    localStorage.setItem("folder", picked);
    setFolder(picked);
    reload(picked);
  }

  const driver = data?.drivers.find((d) => d.card_number === card);
  const days = useMemo(() => new Map((driver?.days ?? []).map((d) => [d.date, d] as [string, Day])), [driver]);
  const lastDate = driver?.days.at(-1)?.date ?? "";
  const shownMonth = month || lastDate.slice(0, 7);
  const shownDate = date || lastDate;
  const day = days.get(shownDate);

  function stepDay(delta: number) {
    const list = driver?.days ?? [];
    const i = list.findIndex((d) => d.date === shownDate);
    const next = list[i + delta];
    if (next) setDate(next.date);
  }

  const last28 = (driver?.days ?? []).slice(-28);

  return (
    <div className="app">
      <header>
        <strong>Tacho Viewer</strong>
        <button onClick={pickFolder}>Vybrat složku</button>
        <button onClick={() => reload()} disabled={!folder || loading}>
          {loading ? "Načítám…" : "Znovu načíst"}
        </button>
        <span className="folder" title={folder}>{folder || "Není vybraná žádná složka"}</span>
        {data && data.drivers.length > 0 && (
          <label>
            Řidič{" "}
            <select value={card} onChange={(e) => { setCard(e.target.value); setMonth(""); setDate(""); }}>
              {data.drivers.map((d) => (
                <option key={d.card_number} value={d.card_number}>
                  {d.first_names} {d.surname} ({d.card_number})
                </option>
              ))}
            </select>
          </label>
        )}
      </header>

      {error && <p className="error">{error}</p>}

      {driver && (
        <>
          <nav>
            {(["overview", "calendar", "day", "vehicles"] as View[]).map((v) => (
              <button key={v} className={view === v ? "active" : ""} onClick={() => setView(v)}>
                {{ overview: "Přehled", calendar: "Kalendář", day: "Den", vehicles: "Vozidla" }[v]}
              </button>
            ))}
            <span className="note">Časy jsou v UTC, jak je ukládá tachograf.</span>
          </nav>

          {view === "overview" && (
            <section className="overview">
              <div className="cards">
                <div><span>Řidič</span>{driver.first_names} {driver.surname}</div>
                <div><span>Číslo karty</span>{driver.card_number}</div>
                <div><span>Platnost karty do</span>{fmtDate(driver.card_expiry)}</div>
                <div><span>Data od – do</span>{fmtDate(driver.days[0]?.date)} – {fmtDate(lastDate)}</div>
                <div><span>Dny se záznamem</span>{driver.days.length}</div>
                <div><span>Ujeto celkem</span>{driver.days.reduce((s, d) => s + d.distance_km, 0)} km</div>
                <div><span>Řízení za posledních 28 záznamů</span>{fmtMin(last28.reduce((s, d) => s + minutesOf(d, "driving"), 0))} h</div>
              </div>
              <h3>Načtené soubory karty ({driver.files.length})</h3>
              <ul>{driver.files.map((f) => <li key={f}>{f}</li>)}</ul>
              {data!.vehicle_files.length > 0 && (
                <p className="note">Souborů z vozidel: {data!.vehicle_files.length} (zobrazení vozidel přijde v další verzi).</p>
              )}
              {data!.errors.length > 0 && (
                <>
                  <h3>Soubory, které se nepodařilo přečíst</h3>
                  <ul className="error">{data!.errors.map((e) => <li key={e}>{e}</li>)}</ul>
                </>
              )}
            </section>
          )}

          {view === "calendar" && (
            <section>
              <div className="toolbar">
                <button onClick={() => setMonth(shiftMonth(shownMonth, -1))}>‹</button>
                <strong>{shownMonth.slice(5)}/{shownMonth.slice(0, 4)}</strong>
                <button onClick={() => setMonth(shiftMonth(shownMonth, 1))}>›</button>
              </div>
              <MonthCalendar month={shownMonth} days={days} onPick={(d) => { setDate(d); setView("day"); }} />
            </section>
          )}

          {view === "day" && (
            <section>
              <div className="toolbar">
                <button onClick={() => stepDay(-1)}>‹</button>
                <strong>{fmtDate(shownDate)}</strong>
                <button onClick={() => stepDay(1)}>›</button>
                {day && <span>{day.distance_km} km</span>}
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

          {view === "vehicles" && (
            <section>
              <table className="list">
                <thead><tr><th>SPZ</th><th>Od</th><th>Do</th><th>Km</th></tr></thead>
                <tbody>
                  {driver.vehicles.map((v, i) => (
                    <tr key={i}>
                      <td>{v.registration}</td>
                      <td>{v.first_use.slice(0, 16).replace("T", " ")}</td>
                      <td>{v.last_use.slice(0, 16).replace("T", " ")}</td>
                      <td>{Math.max(0, v.odometer_end - v.odometer_begin)}</td>
                    </tr>
                  ))}
                </tbody>
              </table>
            </section>
          )}
        </>
      )}

      {data && data.drivers.length === 0 && <p>Ve složce nejsou žádné soubory z karty řidiče.</p>}
    </div>
  );
}

import { Day, fmtMin, minutesOf } from "../types";

const WEEKDAYS = ["Po", "Út", "St", "Čt", "Pá", "So", "Ne"];

interface Props {
  month: string; // YYYY-MM
  days: Map<string, Day>;
  onPick: (date: string) => void;
  /** dates with a violation */
  marked?: Set<string>;
}

/** Month grid with driving time per day and per week (weeks start on Monday). */
export default function MonthCalendar({ month, days, onPick, marked }: Props) {
  const [y, m] = month.split("-").map(Number);
  const first = new Date(Date.UTC(y, m - 1, 1));
  const start = new Date(first);
  start.setUTCDate(1 - ((first.getUTCDay() + 6) % 7));
  const weeks: string[][] = [];
  for (let d = new Date(start); weeks.length < 6; ) {
    const week: string[] = [];
    for (let i = 0; i < 7; i++) {
      week.push(d.toISOString().slice(0, 10));
      d.setUTCDate(d.getUTCDate() + 1);
    }
    weeks.push(week);
    if (d.getUTCMonth() !== m - 1) break;
  }
  return (
    <table className="calendar">
      <thead>
        <tr>
          {WEEKDAYS.map((w) => (
            <th key={w}>{w}</th>
          ))}
          <th>Týden řízení</th>
        </tr>
      </thead>
      <tbody>
        {weeks.map((week) => {
          const weekDriving = week.reduce((s, d) => s + minutesOf(days.get(d), "driving"), 0);
          return (
            <tr key={week[0]}>
              {week.map((d) => {
                const day = days.get(d);
                const driving = minutesOf(day, "driving");
                const inMonth = d.slice(0, 7) === month;
                return (
                  <td
                    key={d}
                    className={`${inMonth ? "" : "other"} ${day ? "has-data" : ""} ${driving ? "drove" : ""}`}
                    onClick={() => day && onPick(d)}
                  >
                    <div className="dnum">
                      {Number(d.slice(8))}
                      {marked?.has(d) && <span className="mark" title="Přestupek">●</span>}
                    </div>
                    {driving > 0 && <div className="drive">{fmtMin(driving)} h</div>}
                    {day && day.distance_km > 0 && <div className="km">{day.distance_km} km</div>}
                  </td>
                );
              })}
              <td className={`week ${weekDriving > 56 * 60 ? "over" : ""}`}>{weekDriving ? `${fmtMin(weekDriving)} h` : ""}</td>
            </tr>
          );
        })}
      </tbody>
    </table>
  );
}

import { Driver, Vehicle, fmtDate } from "../types";
import { addDays, daysUntil } from "./Notices";

function Due({ last, every }: { last: string; every: number }) {
  if (!last) return <td>–</td>;
  const due = addDays(last, every);
  const left = daysUntil(due);
  return <td className={left < 0 ? "bad" : left <= 7 ? "warn" : ""}>{fmtDate(due)} {left < 0 ? "(po termínu)" : `(za ${left} d)`}</td>;
}

/** One table row per driver and per vehicle: deadlines first, because that is what is checked every few weeks. */
export default function Fleet({ drivers, vehicles, onPick, activeCount }: {
  drivers: Driver[];
  vehicles: Vehicle[];
  onPick: (mode: "driver" | "vehicle", id: string) => void;
  activeCount: (d: Driver) => number;
}) {
  return (
    <section>
      <h3>Řidiči</h3>
      <table className="list">
        <thead><tr><th>Řidič</th><th>Poslední stažení</th><th>Další stažení do (28 d)</th><th>Platnost karty</th><th>Data do</th><th>Chybějící období</th><th>Přestupky</th></tr></thead>
        <tbody>
          {drivers.map((d) => {
            const left = d.card_expiry ? daysUntil(d.card_expiry) : null;
            return (
              <tr key={d.card_number} className="clickable" onClick={() => onPick("driver", d.card_number)}>
                <td>{d.first_names} {d.surname}</td>
                <td>{fmtDate(d.last_download)}</td>
                <Due last={d.last_download} every={28} />
                <td className={left !== null && left < 0 ? "bad" : left !== null && left <= 90 ? "warn" : ""}>{fmtDate(d.card_expiry)}</td>
                <td>{fmtDate(d.days.at(-1)?.date ?? "")}</td>
                <td>{d.gaps.length || ""}</td>
                <td>{activeCount(d) || ""}</td>
              </tr>
            );
          })}
        </tbody>
      </table>
      <h3>Vozidla</h3>
      <table className="list">
        <thead><tr><th>SPZ</th><th>Poslední stažení</th><th>Další stažení do (90 d)</th><th>Data do</th><th>Chybějící období</th><th>Události</th></tr></thead>
        <tbody>
          {vehicles.map((v) => (
            <tr key={v.vin} className="clickable" onClick={() => onPick("vehicle", v.vin)}>
              <td>{v.registration || v.vin}</td>
              <td>{fmtDate(v.last_download)}</td>
              <Due last={v.last_download} every={90} />
              <td>{fmtDate(v.days.at(-1)?.date ?? "")}</td>
              <td>{v.gaps.length || ""}</td>
              <td>{v.events.length || ""}</td>
            </tr>
          ))}
        </tbody>
      </table>
    </section>
  );
}

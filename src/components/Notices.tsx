import { Gap, fmtDate } from "../types";

const DAY = 86400000;
export const daysUntil = (iso: string) => Math.ceil((Date.parse(iso.slice(0, 10)) - Date.now()) / DAY);
export const addDays = (iso: string, n: number) => new Date(Date.parse(iso.slice(0, 10)) + n * DAY).toISOString().slice(0, 10);

/**
 * Warnings for the overview: download deadline (card every 28 days, vehicle unit every 90 days,
 * Regulation (EU) 581/2010), card expiry and periods no download covers.
 */
export default function Notices({ lastDownload, downloadEveryDays, cardExpiry, gaps }: {
  lastDownload: string;
  downloadEveryDays: number;
  cardExpiry?: string;
  gaps: Gap[];
}) {
  const items: [string, string][] = [];
  if (lastDownload) {
    const due = addDays(lastDownload, downloadEveryDays);
    const left = daysUntil(due);
    const text = `Poslední stažení dat ${fmtDate(lastDownload)}, další stažení do ${fmtDate(due)}`;
    if (left < 0) items.push(["bad", `${text}: termín už uplynul.`]);
    else if (left <= 7) items.push(["warn", `${text}: zbývá ${left} d.`]);
    else items.push(["info", `${text}.`]);
  }
  if (cardExpiry) {
    const left = daysUntil(cardExpiry);
    if (left < 0) items.push(["bad", `Platnost karty skončila ${fmtDate(cardExpiry)}.`]);
    // a new card takes several weeks to issue
    else if (left <= 90) items.push(["warn", `Platnost karty končí ${fmtDate(cardExpiry)} (za ${left} d). Požádej o novou kartu.`]);
  }
  for (const g of gaps) {
    items.push(["warn", `Chybí stažená data za ${g.from === g.to ? fmtDate(g.from) : `${fmtDate(g.from)} – ${fmtDate(g.to)}`}.`]);
  }
  if (items.length === 0) return null;
  return (
    <ul className="notices">
      {items.map(([kind, text]) => <li key={text} className={kind}>{text}</li>)}
    </ul>
  );
}

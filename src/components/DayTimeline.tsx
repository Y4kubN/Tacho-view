import { ACTIVITY_LABEL, ACTIVITY_ORDER, Day } from "../types";

const LEFT = 110;
const WIDTH = 960;
const LANE = 34;
const TOP = 28;

const x = (min: number) => LEFT + (min / 1440) * (WIDTH - LEFT - 16);

/** 24 h chart of one day, one lane per activity. Faded bars = card was not inserted. */
export default function DayTimeline({ day }: { day: Day }) {
  const height = TOP + ACTIVITY_ORDER.length * LANE + 8;
  return (
    <svg viewBox={`0 0 ${WIDTH} ${height}`} className="timeline" role="img" aria-label="Průběh dne">
      {Array.from({ length: 25 }, (_, h) => (
        <g key={h}>
          <line x1={x(h * 60)} x2={x(h * 60)} y1={TOP - 6} y2={height - 8} className="grid" />
          {h % 2 === 0 && (
            <text x={x(h * 60)} y={TOP - 12} textAnchor="middle" className="tick">
              {h}
            </text>
          )}
        </g>
      ))}
      {ACTIVITY_ORDER.map((a, i) => (
        <g key={a}>
          <text x={8} y={TOP + i * LANE + LANE / 2 + 4} className="lane-label">
            {ACTIVITY_LABEL[a]}
          </text>
          {day.segments
            .filter((s) => s.activity === a)
            .map((s, j) => (
              <rect
                key={j}
                x={x(s.start_min)}
                y={TOP + i * LANE + 6}
                width={Math.max(1, x(s.end_min) - x(s.start_min))}
                height={LANE - 12}
                rx={3}
                className={`bar ${a}${s.card_present ? "" : " no-card"}`}
              >
                <title>{`${ACTIVITY_LABEL[a]} ${Math.floor(s.start_min / 60)}:${String(s.start_min % 60).padStart(2, "0")}–${Math.floor(s.end_min / 60)}:${String(s.end_min % 60).padStart(2, "0")}${s.card_present ? "" : " (karta nevložena)"}`}</title>
              </rect>
            ))}
        </g>
      ))}
    </svg>
  );
}

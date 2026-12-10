/** One-series bar chart: one bar per month of a year. Values are shown on hover and in the table below it. */
const format = (v: number) => v.toLocaleString("cs-CZ", { maximumFractionDigits: 1 });

export default function MonthBars({ title, values, unit }: {
  title: string;
  values: number[]; // 12 values in display units, January first
  unit: string;
}) {
  const W = 600, H = 180, left = 44, bottom = 22, top = 10;
  const max = Math.max(1, ...values);
  // round the axis to a readable step
  const step = 10 ** Math.floor(Math.log10(max));
  const axisMax = Math.ceil(max / step) * step;
  const slot = (W - left) / 12;
  const barW = slot - 2; // 2px surface gap between bars
  const y = (v: number) => top + (H - top - bottom) * (1 - v / axisMax);
  return (
    <figure className="chart">
      <figcaption>{title}</figcaption>
      <svg viewBox={`0 0 ${W} ${H}`} role="img" aria-label={title}>
        {[0, 0.5, 1].map((f) => (
          <g key={f}>
            <line className="grid" x1={left} x2={W} y1={y(axisMax * f)} y2={y(axisMax * f)} />
            <text className="tick" x={left - 6} y={y(axisMax * f) + 4} textAnchor="end">{format(axisMax * f)}</text>
          </g>
        ))}
        {values.map((v, i) => {
          const h = Math.max(0, y(0) - y(v));
          const x = left + i * slot + 1;
          return (
            <g key={i}>
              {h > 0 && (
                <path
                  className="mbar"
                  // 4px rounded data end, square at the baseline
                  d={`M${x},${y(0)} v${-Math.max(0, h - 4)} q0,-4 4,-4 h${barW - 8} q4,0 4,4 v${Math.max(0, h - 4)} z`}
                />
              )}
              {/* hit target covers the whole column */}
              <rect x={x} y={top} width={barW} height={H - top - bottom} fill="transparent">
                <title>{`${MONTHS[i]}: ${format(v)} ${unit}`}</title>
              </rect>
              <text className="tick" x={x + barW / 2} y={H - 6} textAnchor="middle">{MONTHS[i]}</text>
            </g>
          );
        })}
      </svg>
    </figure>
  );
}

export const MONTHS = ["led", "úno", "bře", "dub", "kvě", "čvn", "čvc", "srp", "zář", "říj", "lis", "pro"];

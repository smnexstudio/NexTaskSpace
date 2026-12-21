// Small SVG charts for Reports: bars, two lines, a sparkline and a share
// bar. Each is drawn at its box's real width so text stays at its true
// size, has a summary for screen readers, and a hidden table of its values.
import { useEffect, useRef, useState, type ReactNode } from "react";

/** The width of an element, kept up to date as it resizes. */
function useWidth(fallback: number) {
  const ref = useRef<HTMLDivElement>(null);
  const [w, setW] = useState(fallback);
  useEffect(() => {
    const el = ref.current;
    if (!el || typeof ResizeObserver === "undefined") return;
    const ro = new ResizeObserver(([e]) => setW(Math.max(200, Math.round(e.contentRect.width))));
    ro.observe(el);
    return () => ro.disconnect();
  }, []);
  return { ref, w };
}

/** Round steps for a y axis from 0 to at least `max`. */
function ticks(max: number): number[] {
  const top = Math.max(1, max);
  const raw = top / 3;
  const mag = 10 ** Math.floor(Math.log10(raw));
  const step = [1, 2, 5, 10].map((m) => m * mag).find((s) => s >= raw) ?? raw;
  const out: number[] = [];
  for (let v = 0; v <= top + step * 0.001; v += step) out.push(Math.round(v * 100) / 100);
  if (out[out.length - 1] < top) out.push(out[out.length - 1] + step);
  return out;
}

/** Every nth label, so labels never crowd. */
function labelEvery(count: number, width: number, labelWidth = 48): number {
  return Math.max(1, Math.ceil((count * labelWidth) / Math.max(1, width)));
}

function ScreenReaderTable({ caption, head, rows }: { caption: string; head: string[]; rows: (string | number)[][] }) {
  return (
    <table className="sr-only">
      <caption>{caption}</caption>
      <thead>
        <tr>
          {head.map((h) => (
            <th key={h} scope="col">
              {h}
            </th>
          ))}
        </tr>
      </thead>
      <tbody>
        {rows.map((r, i) => (
          <tr key={i}>
            {r.map((c, j) => (j === 0 ? <th key={j} scope="row">{c}</th> : <td key={j}>{c}</td>))}
          </tr>
        ))}
      </tbody>
    </table>
  );
}

const PAD = { top: 18, right: 8, bottom: 26, left: 30 };

export function BarChart({
  labels,
  values,
  summary,
  unit,
  height = 200,
}: {
  labels: string[];
  values: number[];
  summary: string;
  unit: (v: number) => string;
  height?: number;
}) {
  const { ref, w } = useWidth(560);
  const [hover, setHover] = useState(-1);
  const t = ticks(Math.max(...values, 0));
  const max = t[t.length - 1];
  const plotW = w - PAD.left - PAD.right;
  const plotH = height - PAD.top - PAD.bottom;
  const slot = plotW / Math.max(1, values.length);
  const bw = Math.max(3, Math.min(28, slot * 0.6));
  const y = (v: number) => PAD.top + plotH - (v / max) * plotH;
  const every = labelEvery(values.length, plotW);
  const last = values.length - 1;
  return (
    <div ref={ref} className="chart">
      <svg width={w} height={height} role="img" aria-label={summary}>
        {t.map((v) => (
          <g key={v}>
            <line className="chart-grid" x1={PAD.left} x2={w - PAD.right} y1={y(v)} y2={y(v)} />
            <text className="chart-tick" x={PAD.left - 6} y={y(v) + 4} textAnchor="end">
              {v}
            </text>
          </g>
        ))}
        <line className="chart-axis" x1={PAD.left} x2={w - PAD.right} y1={y(0)} y2={y(0)} />
        {values.map((v, i) => {
          const cx = PAD.left + slot * i + slot / 2;
          const x = cx - bw / 2;
          const top = y(v);
          const r = Math.min(4, bw / 2, (y(0) - top) / 2);
          const d =
            v > 0
              ? `M${x},${y(0)} V${top + r} Q${x},${top} ${x + r},${top} H${x + bw - r} Q${x + bw},${top} ${x + bw},${top + r} V${y(0)} Z`
              : "";
          return (
            <g key={i}>
              <rect
                className="chart-hit"
                x={PAD.left + slot * i}
                y={PAD.top}
                width={slot}
                height={plotH}
                onMouseEnter={() => setHover(i)}
                onMouseLeave={() => setHover(-1)}
              />
              {d && <path className={hover === -1 || hover === i ? "chart-bar" : "chart-bar dim"} d={d} />}
              {i % every === (last % every) && (
                <text className="chart-tick" x={cx} y={height - 8} textAnchor="middle">
                  {labels[i]}
                </text>
              )}
            </g>
          );
        })}
        {values.length > 0 && hover === -1 && (
          <text className="chart-value" x={PAD.left + slot * last + slot / 2} y={y(values[last]) - 6} textAnchor="middle">
            {values[last]}
          </text>
        )}
      </svg>
      {hover >= 0 && (
        <div className="chart-tip" style={{ left: Math.min(w - 70, Math.max(70, PAD.left + slot * hover + slot / 2)) }}>
          <strong>{unit(values[hover])}</strong>
          <span>{labels[hover]}</span>
        </div>
      )}
      <ScreenReaderTable caption={summary} head={["", "Value"]} rows={labels.map((l, i) => [l, values[i]])} />
    </div>
  );
}

export type LineSeries = { name: string; values: number[]; className: string; dashed?: boolean };

export function LineChart({
  labels,
  series,
  summary,
  height = 190,
}: {
  labels: string[];
  series: LineSeries[];
  summary: string;
  height?: number;
}) {
  const { ref, w } = useWidth(560);
  const [hover, setHover] = useState(-1);
  const endLabel = 84;
  const t = ticks(Math.max(0, ...series.flatMap((s) => s.values)));
  const max = t[t.length - 1];
  const n = labels.length;
  const plotW = w - PAD.left - endLabel;
  const plotH = height - PAD.top - PAD.bottom;
  const x = (i: number) => PAD.left + (n <= 1 ? plotW / 2 : (plotW / (n - 1)) * i);
  const y = (v: number) => PAD.top + plotH - (v / max) * plotH;
  const every = labelEvery(n, plotW, 56);
  // End labels: keep them at least 14px apart.
  const ends = series.map((s) => ({ s, y: y(s.values[n - 1] ?? 0) }));
  if (ends.length === 2 && Math.abs(ends[0].y - ends[1].y) < 14) {
    const mid = (ends[0].y + ends[1].y) / 2;
    const up = ends[0].y <= ends[1].y ? 0 : 1;
    ends[up].y = mid - 7;
    ends[1 - up].y = mid + 7;
  }
  return (
    <div ref={ref} className="chart">
      <svg width={w} height={height} role="img" aria-label={summary}>
        {t.map((v) => (
          <g key={v}>
            <line className="chart-grid" x1={PAD.left} x2={PAD.left + plotW} y1={y(v)} y2={y(v)} />
            <text className="chart-tick" x={PAD.left - 6} y={y(v) + 4} textAnchor="end">
              {v}
            </text>
          </g>
        ))}
        {hover >= 0 && <line className="chart-cross" x1={x(hover)} x2={x(hover)} y1={PAD.top} y2={PAD.top + plotH} />}
        {series.map((s) => (
          <polyline
            key={s.name}
            className={`chart-line ${s.className}`}
            strokeDasharray={s.dashed ? "5 4" : undefined}
            points={s.values.map((v, i) => `${x(i).toFixed(1)},${y(v).toFixed(1)}`).join(" ")}
          />
        ))}
        {ends.map(({ s, y: ly }) => (
          <g key={s.name}>
            <circle className={`chart-dot ${s.className}`} cx={x(n - 1)} cy={y(s.values[n - 1] ?? 0)} r={4} />
            <text className="chart-end" x={x(n - 1) + 10} y={ly + 4}>
              {s.name} {s.values[n - 1] ?? 0}
            </text>
          </g>
        ))}
        {labels.map((l, i) =>
          i % every === ((n - 1) % every) ? (
            <text key={i} className="chart-tick" x={x(i)} y={height - 8} textAnchor="middle">
              {l}
            </text>
          ) : null,
        )}
        {labels.map((_, i) => (
          <rect
            key={i}
            className="chart-hit"
            x={x(i) - plotW / Math.max(1, n - 1) / 2}
            y={PAD.top}
            width={plotW / Math.max(1, n - 1)}
            height={plotH}
            onMouseEnter={() => setHover(i)}
            onMouseLeave={() => setHover(-1)}
          />
        ))}
      </svg>
      {hover >= 0 && (
        <div className="chart-tip" style={{ left: Math.min(w - 80, Math.max(80, x(hover))) }}>
          <span>{labels[hover]}</span>
          {series.map((s) => (
            <strong key={s.name}>
              {s.name} {s.values[hover]}
            </strong>
          ))}
        </div>
      )}
      <ScreenReaderTable
        caption={summary}
        head={["", ...series.map((s) => s.name)]}
        rows={labels.map((l, i) => [l, ...series.map((s) => s.values[i])])}
      />
    </div>
  );
}

export function Sparkline({ values, label }: { values: number[]; label: string }) {
  if (values.length < 2) return null;
  const mn = Math.min(...values);
  const mx = Math.max(...values);
  const pts = values
    .map((v, i) => `${(2 + (92 / (values.length - 1)) * i).toFixed(1)},${(26 - ((v - mn) / (mx - mn || 1)) * 24).toFixed(1)}`)
    .join(" ");
  return (
    <svg className="spark" viewBox="0 0 96 28" preserveAspectRatio="none" role="img" aria-label={label}>
      <polyline points={pts} vectorEffect="non-scaling-stroke" />
    </svg>
  );
}

export type Share = { key: string; name: ReactNode; label: string; color: string; value: number };

/** One bar split into shares, with 2px gaps between them. */
export function ShareBar({ shares, summary }: { shares: Share[]; summary: string }) {
  const total = shares.reduce((s, x) => s + x.value, 0);
  if (total <= 0) return null;
  const parts = shares.filter((s) => s.value > 0);
  return (
    <div className="share-bar" role="img" aria-label={summary}>
      {parts.map((s) => (
        <span key={s.key} title={`${s.label}: ${Math.round((s.value / total) * 100)}%`} style={{ flexGrow: s.value, background: s.color }} />
      ))}
    </div>
  );
}

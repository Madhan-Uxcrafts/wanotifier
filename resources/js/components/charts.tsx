import { type KeyboardEvent, type PointerEvent, useEffect, useRef, useState } from 'react';

import { type ComparisonChart, type Series, type StackedChart, axisTicks, formatDate } from '@/types/reports';

// Neighbours in this order stay apart for people who are colour-blind...
const COLORS = ['#257de0', '#f47230', '#00b894', '#f2a600', '#ee7fac', '#008a17', '#6a4ce2', '#ec4647'];

const HEIGHT = 240;
const MARGIN = { top: 12, right: 8, bottom: 26, left: 48 };
const MAX_BAR = 24;

function colorOf(series: Series): string {
    return COLORS[series.color % COLORS.length];
}

function Legend({ series }: { series: Series[] }) {
    if (series.length < 2) {
        return null;
    }

    return (
        <ul className="flex flex-wrap gap-x-4 gap-y-1 text-xs text-slate-600">
            {series.map((item) => (
                <li key={item.label} className="flex items-center gap-1.5">
                    <span aria-hidden className="size-2.5 rounded-xs" style={{ backgroundColor: colorOf(item) }} />
                    {item.label}
                </li>
            ))}
        </ul>
    );
}

/** Columns for each day or week. The numbers of one column show above the chart on hover, touch and arrow keys. */
export function StackedColumns({ chart }: { chart: StackedChart }) {
    const frame = useRef<HTMLDivElement>(null);
    const [width, setWidth] = useState(0);
    const [active, setActive] = useState<number | null>(null);
    const { days, series, weekly } = chart;

    useEffect(() => {
        const element = frame.current;
        if (!element) {
            return;
        }
        const observer = new ResizeObserver(([entry]) => setWidth(entry.contentRect.width));
        observer.observe(element);

        return () => observer.disconnect();
    }, []);

    const totals = days.map((_, day) => series.reduce((sum, item) => sum + (item.values[day] ?? 0), 0));
    const ticks = axisTicks(Math.max(0, ...totals));
    const plotWidth = Math.max(0, width - MARGIN.left - MARGIN.right);
    const plotHeight = HEIGHT - MARGIN.top - MARGIN.bottom;
    const slot = plotWidth / days.length;
    const bar = Math.min(MAX_BAR, Math.max(1, slot * 0.75));
    const y = (value: number) => MARGIN.top + plotHeight * (1 - value / ticks[ticks.length - 1]);
    const labelEvery = Math.max(1, Math.ceil(56 / Math.max(slot, 0.1)));
    const label = (day: number) => `${weekly ? 'Week from ' : ''}${formatDate(days[day])}`;
    const shown = active !== null && active < days.length ? active : null;

    function point(event: PointerEvent<SVGSVGElement>) {
        const x = event.clientX - event.currentTarget.getBoundingClientRect().left - MARGIN.left;
        setActive(Math.min(days.length - 1, Math.max(0, Math.floor(x / slot))));
    }

    function step(event: KeyboardEvent) {
        const change = { ArrowLeft: -1, ArrowRight: 1 }[event.key];
        if (change === undefined) {
            return;
        }
        event.preventDefault();
        setActive((day) => Math.min(days.length - 1, Math.max(0, day === null ? days.length - 1 : day + change)));
    }

    return (
        <figure className="space-y-3">
            <figcaption className="space-y-2">
                <Legend series={series} />
                <p aria-live="polite" className="min-h-10 text-xs text-slate-600 sm:min-h-5">
                    {shown === null ? (
                        <>
                            {weekly ? 'Each column is a week.' : 'Each column is a day.'} Point at one, or use the arrow
                            keys, to see its numbers.
                        </>
                    ) : (
                        <>
                            {label(shown)}:{' '}
                            <strong className="font-semibold text-slate-900">{totals[shown].toLocaleString()}</strong>
                            {series.length > 1 &&
                                series
                                    .filter((item) => item.values[shown])
                                    .map((item) => (
                                        <span key={item.label}>
                                            {' · '}
                                            {item.label}{' '}
                                            <strong className="font-semibold text-slate-900">
                                                {item.values[shown]?.toLocaleString()}
                                            </strong>
                                        </span>
                                    ))}
                        </>
                    )}
                </p>
            </figcaption>

            <div ref={frame}>
                {width > 0 && (
                    <svg
                        width={width}
                        height={HEIGHT}
                        role="img"
                        aria-label={`${chart.title}, ${formatDate(days[0])} to ${formatDate(days[days.length - 1])}. The table below has the numbers.`}
                        tabIndex={0}
                        onPointerMove={point}
                        onPointerDown={point}
                        onPointerLeave={() => setActive(null)}
                        onKeyDown={step}
                        onBlur={() => setActive(null)}
                        className="block touch-pan-y rounded focus-visible:outline-2 focus-visible:outline-emerald-500"
                    >
                        {ticks.map((tick) => (
                            <g key={tick}>
                                <line
                                    x1={MARGIN.left}
                                    x2={width - MARGIN.right}
                                    y1={y(tick)}
                                    y2={y(tick)}
                                    className="stroke-slate-200"
                                />
                                <text
                                    x={MARGIN.left - 8}
                                    y={y(tick) + 4}
                                    textAnchor="end"
                                    className="fill-slate-500 text-[11px] tabular-nums"
                                >
                                    {compact(tick, ticks[ticks.length - 1])}
                                </text>
                            </g>
                        ))}

                        {shown !== null && (
                            <rect
                                x={MARGIN.left + slot * shown}
                                y={MARGIN.top}
                                width={slot}
                                height={plotHeight}
                                className="fill-slate-100"
                            />
                        )}

                        {days.map((day, index) => {
                            const x = MARGIN.left + slot * index + (slot - bar) / 2;
                            let below = 0;

                            return (
                                <g key={day}>
                                    {series.map((item) => {
                                        const value = item.values[index] ?? 0;
                                        if (value === 0) {
                                            return null;
                                        }
                                        const bottom = y(below);
                                        below += value;
                                        const top = y(below);
                                        const isTop = below === totals[index];
                                        // White space keeps the parts of a column apart, where there's room for it...
                                        const gap = !isTop && bottom - top > 4 ? 2 : 0;

                                        return (
                                            <path
                                                key={item.label}
                                                d={column(x, top + gap, bar, bottom - top - gap, isTop)}
                                                fill={colorOf(item)}
                                            />
                                        );
                                    })}
                                    {index % labelEvery === 0 && x + 40 < width && (
                                        <text
                                            x={MARGIN.left + slot * index + slot / 2}
                                            y={HEIGHT - 8}
                                            textAnchor={days.length === 1 ? 'middle' : index === 0 ? 'start' : 'middle'}
                                            className="fill-slate-500 text-[11px]"
                                        >
                                            {formatDate(day, false)}
                                        </text>
                                    )}
                                </g>
                            );
                        })}
                    </svg>
                )}
            </div>
        </figure>
    );
}

/** A column with its base square, and rounded at the top if it ends there. */
function column(x: number, y: number, width: number, height: number, rounded: boolean): string {
    const radius = rounded ? Math.min(4, width / 2, height) : 0;

    return `M${x},${y + height}V${y + radius}q0,${-radius} ${radius},${-radius}h${width - 2 * radius}q${radius},0 ${radius},${radius}V${y + height}Z`;
}

function compact(value: number, highest: number): string {
    return highest < 10_000
        ? value.toLocaleString()
        : new Intl.NumberFormat('en', { notation: 'compact', maximumFractionDigits: 1 }).format(value);
}

/** Bars from 0 to 100% for each thing, with the percentage next to each bar. */
export function ComparisonBars({ chart }: { chart: ComparisonChart }) {
    return (
        <figure className="space-y-4">
            <figcaption>
                <Legend series={chart.series} />
            </figcaption>
            <ul className="grid gap-x-8 gap-y-5 md:grid-cols-2">
                {chart.labels.map((label, row) => (
                    <li key={row} className="min-w-0 space-y-1.5">
                        <p className="truncate text-sm font-medium" title={label}>
                            {label}
                        </p>
                        {chart.series.map((item) => {
                            const value = item.values[row];

                            return (
                                <div key={item.label} className="flex items-center gap-2 text-xs text-slate-600">
                                    <span className="w-16 shrink-0">{item.label}</span>
                                    <span className="h-3 flex-1">
                                        <span
                                            aria-hidden
                                            className="block h-3 rounded-r"
                                            style={{
                                                width: `${Math.min(100, value ?? 0)}%`,
                                                backgroundColor: colorOf(item),
                                            }}
                                        />
                                    </span>
                                    <span className="w-12 shrink-0 text-right tabular-nums">
                                        {value === null ? '–' : `${value}%`}
                                    </span>
                                </div>
                            );
                        })}
                    </li>
                ))}
            </ul>
        </figure>
    );
}

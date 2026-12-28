import { Link, router } from '@inertiajs/react';
import { useState } from 'react';

import { ComparisonBars, StackedColumns } from '@/components/charts';
import { Button, Card, EmptyState, Input, LinkButton, Select, SortButton } from '@/components/ui';
import { countries } from '@/countries';
import { useCompany } from '@/hooks/useCompany';
import AppLayout from '@/layouts/AppLayout';
import {
    type Cell,
    type ColumnKind,
    type Report,
    type ReportFilters,
    type ReportTable,
    formatDate,
    formatMoney,
    sortRows,
} from '@/types/reports';

interface Props {
    slug: string;
    title: string;
    report: Report;
    filters: ReportFilters;
    today: string;
    max_reply_days: number;
    timezone: string;
    currency: string | null;
}

const ranges: [ReportFilters['range'], string][] = [
    ['today', 'Today'],
    ['last_7_days', 'Last 7 days'],
    ['last_30_days', 'Last 30 days'],
    ['this_month', 'This month'],
    ['custom', 'Chosen dates'],
];

const PAGE = 50;

export default function Show({ slug, title, report, filters, today, max_reply_days, timezone, currency }: Props) {
    const { path } = useCompany();
    const [loading, setLoading] = useState(false);
    const uri = path(`/reports/${slug}`);
    const query = queryOf(filters);

    function apply(changes: Partial<ReportFilters>) {
        router.get(uri, queryOf({ ...filters, ...changes }), {
            preserveState: true,
            preserveScroll: true,
            onStart: () => setLoading(true),
            onFinish: () => setLoading(false),
        });
    }

    return (
        <AppLayout
            title={title}
            actions={
                <>
                    <LinkButton href={path('/reports/prices')} variant="secondary">
                        Message prices
                    </LinkButton>
                    <LinkButton href={path('/reports')} variant="secondary">
                        All reports
                    </LinkButton>
                </>
            }
        >
            <Filters
                key={JSON.stringify(filters)}
                filters={filters}
                today={today}
                maxReplyDays={max_reply_days}
                onChange={apply}
            />
            <p className="text-sm text-slate-600" aria-live="polite">
                {loading
                    ? 'Counting…'
                    : `${formatDate(filters.from)}${filters.from === filters.to ? '' : ` to ${formatDate(filters.to)}`}, in ${timezone} time`}
            </p>

            <div className={`space-y-6 transition-opacity ${loading ? 'opacity-50' : ''}`}>
                <dl className="grid grid-cols-2 gap-4 sm:grid-cols-3 lg:grid-cols-4">
                    {report.figures.map((figure) => (
                        <div
                            key={figure.label}
                            className="min-w-0 rounded-xl border border-slate-200 bg-white p-4 shadow-xs"
                        >
                            <dt className="text-xs text-slate-500">{figure.label}</dt>
                            <dd className="mt-1 text-xl font-semibold break-words">
                                <Value cell={figure.value} kind={figure.kind} currency={currency} />
                            </dd>
                            {figure.note && <dd className="mt-0.5 text-xs text-slate-500">{figure.note}</dd>}
                        </div>
                    ))}
                </dl>

                {report.charts.map((chart) => (
                    <Card key={chart.title} title={chart.title}>
                        {chart.series.length === 0 ? (
                            <EmptyState title="Nothing to show for this period" />
                        ) : chart.type === 'stacked' ? (
                            <StackedColumns chart={chart} />
                        ) : (
                            <ComparisonBars chart={chart} />
                        )}
                    </Card>
                ))}

                {report.tables.map((table) => (
                    <Card
                        key={table.key}
                        title={table.title}
                        actions={
                            table.rows.length > 0 && (
                                <a
                                    href={`${uri}/${table.key}/export?${new URLSearchParams(query)}`}
                                    className="shrink-0 text-sm font-medium text-emerald-700 hover:underline"
                                >
                                    Download CSV
                                </a>
                            )
                        }
                    >
                        <Rows table={table} currency={currency} />
                    </Card>
                ))}

                <section className="text-sm text-slate-600">
                    <h2 className="font-semibold text-slate-900">How this is counted</h2>
                    <ul className="mt-2 list-disc space-y-1 pl-5">
                        {report.notes.map((note) => (
                            <li key={note}>{note}</li>
                        ))}
                    </ul>
                </section>
            </div>
        </AppLayout>
    );
}

function queryOf({ range, from, to, reply_days }: ReportFilters): Record<string, string> {
    return {
        range,
        ...(range === 'custom' && { from, to }),
        ...(reply_days !== null && { reply_days: String(reply_days) }),
    };
}

function Filters({
    filters,
    today,
    maxReplyDays,
    onChange,
}: {
    filters: ReportFilters;
    today: string;
    maxReplyDays: number;
    onChange: (changes: Partial<ReportFilters>) => void;
}) {
    const [range, setRange] = useState(filters.range);
    const [from, setFrom] = useState(filters.from);
    const [to, setTo] = useState(filters.to);

    return (
        <form
            className="flex flex-wrap items-end gap-3"
            onSubmit={(event) => {
                event.preventDefault();
                onChange({ range, from, to });
            }}
        >
            <label className="space-y-1 text-xs font-medium text-slate-600">
                <span className="block">Period</span>
                <Select
                    value={range}
                    onChange={(event) => {
                        const chosen = event.target.value as ReportFilters['range'];
                        setRange(chosen);
                        if (chosen !== 'custom') {
                            onChange({ range: chosen });
                        }
                    }}
                >
                    {ranges.map(([value, label]) => (
                        <option key={value} value={value}>
                            {label}
                        </option>
                    ))}
                </Select>
            </label>

            {range === 'custom' && (
                <>
                    <label className="space-y-1 text-xs font-medium text-slate-600">
                        <span className="block">From</span>
                        <Input
                            type="date"
                            required
                            max={today}
                            value={from}
                            onChange={(event) => setFrom(event.target.value)}
                        />
                    </label>
                    <label className="space-y-1 text-xs font-medium text-slate-600">
                        <span className="block">To</span>
                        <Input
                            type="date"
                            required
                            max={today}
                            value={to}
                            onChange={(event) => setTo(event.target.value)}
                        />
                    </label>
                    <Button type="submit">Show</Button>
                    <p className="pb-2 text-xs text-slate-500">At most a year at a time.</p>
                </>
            )}

            {filters.reply_days !== null && (
                <label className="space-y-1 text-xs font-medium text-slate-600">
                    <span className="block">Count replies within</span>
                    <Select
                        value={filters.reply_days}
                        onChange={(event) => onChange({ reply_days: Number(event.target.value) })}
                    >
                        {Array.from({ length: maxReplyDays }, (_, index) => index + 1).map((days) => (
                            <option key={days} value={days}>
                                {days === 1 ? '1 day' : `${days} days`}
                            </option>
                        ))}
                    </Select>
                </label>
            )}
        </form>
    );
}

function Rows({ table, currency }: { table: ReportTable; currency: string | null }) {
    const [sort, setSort] = useState<{ column: number; direction: 'asc' | 'desc' } | null>(null);
    const [size, setSize] = useState(PAGE);

    if (table.rows.length === 0) {
        return <EmptyState title={table.empty} />;
    }

    const rows = sort ? sortRows(table.rows, sort.column, sort.direction) : table.rows;

    return (
        <div className="space-y-4">
            <div className="overflow-x-auto">
                <table className="w-full text-left text-sm">
                    <thead className="border-b border-slate-200 text-xs text-slate-500 uppercase">
                        <tr>
                            {table.columns.map((column, index) => (
                                <th
                                    key={column.label}
                                    className={`py-2 pr-4 font-medium whitespace-nowrap last:pr-0 ${isNumeric(column.kind) ? 'text-right' : ''}`}
                                >
                                    <SortButton
                                        label={column.label}
                                        direction={sort?.column === index ? sort.direction : null}
                                        onClick={() =>
                                            setSort({
                                                column: index,
                                                direction:
                                                    sort?.column === index
                                                        ? sort.direction === 'asc'
                                                            ? 'desc'
                                                            : 'asc'
                                                        : isNumeric(column.kind)
                                                          ? 'desc'
                                                          : 'asc',
                                            })
                                        }
                                    />
                                </th>
                            ))}
                        </tr>
                    </thead>
                    <tbody className="divide-y divide-slate-100">
                        {rows.slice(0, size).map((row, index) => (
                            <tr key={index}>
                                {row.map((cell, position) => {
                                    const { kind, label } = table.columns[position];

                                    return (
                                        <td
                                            key={label}
                                            className={`py-2.5 pr-4 last:pr-0 ${isNumeric(kind) ? 'text-right whitespace-nowrap tabular-nums' : 'min-w-28'}`}
                                        >
                                            <Value cell={cell} kind={kind} currency={currency} />
                                        </td>
                                    );
                                })}
                            </tr>
                        ))}
                    </tbody>
                </table>
            </div>
            {rows.length > size && (
                <Button variant="secondary" onClick={() => setSize(rows.length)}>
                    Show all {rows.length.toLocaleString()} rows
                </Button>
            )}
        </div>
    );
}

function isNumeric(kind: ColumnKind): boolean {
    return kind === 'number' || kind === 'percent' || kind === 'money';
}

function Value({ cell, kind, currency }: { cell: Cell; kind: ColumnKind; currency: string | null }) {
    const { path } = useCompany();

    if (cell === null) {
        return <span className="text-slate-500">–</span>;
    }
    if (typeof cell === 'object') {
        return (
            <Link href={path(cell.path)} className="font-medium text-emerald-700 hover:underline">
                {cell.text}
            </Link>
        );
    }
    if (typeof cell === 'number') {
        if (kind === 'money') {
            return formatMoney(cell, currency ?? 'USD');
        }

        return kind === 'percent' ? `${cell}%` : cell.toLocaleString();
    }
    if (kind === 'day') {
        return <span className="whitespace-nowrap">{formatDate(cell)}</span>;
    }

    return kind === 'country' ? countryName(cell) : cell;
}

function countryName(code: string): string {
    const names = countries.filter((country) => country.code === code).map((country) => country.name);

    return names.length === 0 || names.length > 3 ? `+${code}` : `${names.join(', ')} (+${code})`;
}

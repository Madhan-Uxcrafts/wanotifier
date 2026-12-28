export type ColumnKind = 'text' | 'number' | 'percent' | 'money' | 'day' | 'country';

/** `path` is within the company, and `null` means that there is nothing to show. */
export type Cell = string | number | { text: string; path: string } | null;

export interface Figure {
    label: string;
    kind: ColumnKind;
    value: Cell;
    note: string | null;
}

export interface Series {
    label: string;
    /** Its place among the chart colors. */
    color: number;
    values: (number | null)[];
}

export interface StackedChart {
    type: 'stacked';
    title: string;
    days: string[];
    weekly: boolean;
    series: Series[];
}

export interface ComparisonChart {
    type: 'comparison';
    title: string;
    labels: string[];
    series: Series[];
}

export type Chart = StackedChart | ComparisonChart;

export interface ReportTable {
    key: string;
    title: string;
    empty: string;
    columns: { label: string; kind: ColumnKind }[];
    rows: Cell[][];
}

export interface Report {
    figures: Figure[];
    charts: Chart[];
    tables: ReportTable[];
    notes: string[];
}

export interface ReportFilters {
    range: 'today' | 'last_7_days' | 'last_30_days' | 'this_month' | 'custom';
    from: string;
    to: string;
    reply_days: number | null;
}

/** Amounts arrive in millionths, which keeps tiny prices exact. */
export function formatMoney(millionths: number, currency: string): string {
    const amount = millionths / 1_000_000;

    return new Intl.NumberFormat(undefined, {
        style: 'currency',
        currency,
        maximumFractionDigits: Math.abs(amount) < 1 ? 4 : 2,
    }).format(amount);
}

/** A calendar day such as `2026-12-28`, which must not shift with the reader's own timezone. */
export function formatDate(day: string, withYear = true): string {
    return new Date(`${day}T00:00:00Z`).toLocaleDateString('en-GB', {
        day: 'numeric',
        month: 'short',
        year: withYear ? 'numeric' : undefined,
        timeZone: 'UTC',
    });
}

/** Round numbers for an axis, from 0 to at least `highest`. */
export function axisTicks(highest: number): number[] {
    if (highest <= 0) {
        return [0, 1];
    }

    const rough = highest / 4;
    const magnitude = 10 ** Math.floor(Math.log10(rough));
    const step = Math.max(1, ([1, 2, 5, 10].find((size) => size * magnitude >= rough) ?? 10) * magnitude);
    const ticks = [0];
    while (ticks[ticks.length - 1] < highest) {
        ticks.push(ticks.length * step);
    }

    return ticks;
}

export function sortValue(cell: Cell): string | number | null {
    return typeof cell === 'object' && cell !== null ? cell.text : cell;
}

/** Sorts a copy of the rows by one column. Rows with nothing in it always come last. */
export function sortRows(rows: Cell[][], column: number, direction: 'asc' | 'desc'): Cell[][] {
    return [...rows].sort((a, b) => {
        const [left, right] = [sortValue(a[column]), sortValue(b[column])];
        if (left === null || right === null) {
            return Number(left === null) - Number(right === null);
        }
        const order =
            typeof left === 'number' && typeof right === 'number'
                ? left - right
                : String(left).localeCompare(String(right));

        return direction === 'asc' ? order : -order;
    });
}

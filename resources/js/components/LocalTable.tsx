import { type ReactNode, useState } from 'react';

import { Card, Input, PageSize, SortButton } from '@/components/ui';

interface Column<T> {
    label: string;
    sortBy?: (row: T) => string | number;
    render: (row: T) => ReactNode;
}

interface Props<T> {
    rows: T[];
    columns: Column<T>[];
    searchBy: (row: T) => string;
    actions: (row: T) => ReactNode;
    empty: ReactNode;
}

/** A searchable, sortable table for records that are few enough to load all at once. */
export function LocalTable<T extends { id: number }>({ rows, columns, searchBy, actions, empty }: Props<T>) {
    const [search, setSearch] = useState('');
    const [sort, setSort] = useState<{ index: number; direction: 'asc' | 'desc' } | null>(null);
    const [size, setSize] = useState(10);
    const [requestedPage, setPage] = useState(1);

    if (rows.length === 0) {
        return <Card>{empty}</Card>;
    }

    const found = rows.filter((row) => searchBy(row).toLowerCase().includes(search.trim().toLowerCase()));
    const sortBy = sort && columns[sort.index].sortBy;
    if (sort && sortBy) {
        found.sort((a, b) => {
            const [left, right] = [sortBy(a), sortBy(b)];
            const order =
                typeof left === 'number' && typeof right === 'number'
                    ? left - right
                    : String(left).localeCompare(String(right));

            return sort.direction === 'asc' ? order : -order;
        });
    }

    const pages = Math.max(1, Math.ceil(found.length / size));
    const page = Math.min(requestedPage, pages);
    const start = (page - 1) * size;
    const visible = found.slice(start, start + size);

    return (
        <Card>
            <div className="space-y-4">
                <Input
                    type="search"
                    placeholder="Search…"
                    aria-label="Search"
                    value={search}
                    onChange={(event) => {
                        setSearch(event.target.value);
                        setPage(1);
                    }}
                    className="max-w-xs"
                />

                <div className="overflow-x-auto">
                    <table className="w-full text-left text-sm">
                        <thead className="border-b border-slate-200 text-xs text-slate-500 uppercase">
                            <tr>
                                {columns.map((column, index) => (
                                    <th key={column.label} className="py-2 pr-4 font-medium">
                                        {column.sortBy ? (
                                            <SortButton
                                                label={column.label}
                                                direction={sort?.index === index ? sort.direction : null}
                                                onClick={() =>
                                                    setSort({
                                                        index,
                                                        direction:
                                                            sort?.index === index && sort.direction === 'asc'
                                                                ? 'desc'
                                                                : 'asc',
                                                    })
                                                }
                                            />
                                        ) : (
                                            column.label
                                        )}
                                    </th>
                                ))}
                                <th className="py-2" />
                            </tr>
                        </thead>
                        <tbody className="divide-y divide-slate-100">
                            {visible.map((row) => (
                                <tr key={row.id}>
                                    {columns.map((column) => (
                                        <td key={column.label} className="py-2.5 pr-4">
                                            {column.render(row)}
                                        </td>
                                    ))}
                                    <td className="py-2.5 text-right whitespace-nowrap">{actions(row)}</td>
                                </tr>
                            ))}
                        </tbody>
                    </table>
                    {visible.length === 0 && (
                        <p className="py-8 text-center text-sm text-slate-500">Nothing matches your search.</p>
                    )}
                </div>

                <div className="flex flex-wrap items-center justify-between gap-3 text-sm text-slate-500">
                    <PageSize
                        value={size}
                        onChange={(value) => {
                            setSize(value);
                            setPage(1);
                        }}
                    />
                    <span>
                        Showing {found.length === 0 ? 0 : start + 1} to {start + visible.length} of {found.length}{' '}
                        entries
                    </span>
                    <span className="flex items-center gap-1">
                        <button
                            type="button"
                            disabled={page === 1}
                            onClick={() => setPage(page - 1)}
                            className="rounded-md px-3 py-1.5 hover:bg-slate-100 disabled:opacity-40"
                        >
                            Previous
                        </button>
                        <button
                            type="button"
                            disabled={page === pages}
                            onClick={() => setPage(page + 1)}
                            className="rounded-md px-3 py-1.5 hover:bg-slate-100 disabled:opacity-40"
                        >
                            Next
                        </button>
                    </span>
                </div>
            </div>
        </Card>
    );
}

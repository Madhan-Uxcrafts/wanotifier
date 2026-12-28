import { useState } from 'react';

import { Input } from '@/components/ui';
import type { User } from '@/types';

/** Checkboxes to choose any number of the company's people. */
export function PeoplePicker({
    label,
    users,
    chosen,
    error,
    onChange,
}: {
    label: string;
    users: User[];
    chosen: number[];
    error?: string;
    onChange: (ids: number[]) => void;
}) {
    const [search, setSearch] = useState('');
    const found = users.filter((user) =>
        `${user.name} ${user.email}`.toLowerCase().includes(search.trim().toLowerCase()),
    );

    return (
        <fieldset className="space-y-1.5">
            <legend className="text-sm font-medium text-slate-700">
                {label} <span className="font-normal text-slate-500">({chosen.length} chosen)</span>
            </legend>
            {users.length > 8 && (
                <Input
                    type="search"
                    placeholder="Search people"
                    aria-label="Search people"
                    value={search}
                    onChange={(event) => setSearch(event.target.value)}
                />
            )}
            <div className="max-h-56 divide-y divide-slate-100 overflow-y-auto rounded-lg border border-slate-200">
                {found.map((user) => (
                    <label key={user.id} className="flex items-center gap-3 px-3 py-2 text-sm hover:bg-slate-50">
                        <input
                            type="checkbox"
                            className="accent-emerald-600"
                            checked={chosen.includes(user.id)}
                            onChange={(event) =>
                                onChange(
                                    event.target.checked ? [...chosen, user.id] : chosen.filter((id) => id !== user.id),
                                )
                            }
                        />
                        <span className="min-w-0 truncate">
                            {user.name} <span className="text-slate-500">{user.email}</span>
                        </span>
                    </label>
                ))}
                {found.length === 0 && <p className="px-3 py-2 text-sm text-slate-500">Nobody matches.</p>}
            </div>
            {error && <p className="text-xs text-rose-600">{error}</p>}
        </fieldset>
    );
}

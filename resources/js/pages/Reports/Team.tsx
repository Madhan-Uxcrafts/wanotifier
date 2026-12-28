import { router } from '@inertiajs/react';
import { useState } from 'react';

import { Card, EmptyState, Field, Input, Select } from '@/components/ui';
import { useCompany } from '@/hooks/useCompany';
import AppLayout from '@/layouts/AppLayout';
import { type Team, type User, formatDuration } from '@/types';

interface Performance {
    id: number;
    name: string;
    former: boolean;
    messages: number;
    chats: number;
    first_replies: number;
    first_reply_seconds: number | null;
    assigned: number;
    passed_on: number;
}

interface Filters {
    from: string;
    to: string;
    team: number | null;
    member: number | null;
}

interface Props {
    report: { members: Performance[]; total: Performance; hours: number[] };
    teams: Team[];
    users: User[];
    timezone: string;
    filters: Filters;
}

export default function TeamReport({ report, teams, users, timezone, filters }: Props) {
    const { path } = useCompany();
    const { members, total, hours } = report;

    function filter(changes: Partial<Filters>) {
        const next = { ...filters, ...changes };
        router.get(
            path('/reports/team'),
            { from: next.from, to: next.to, team: next.team ?? undefined, member: next.member ?? undefined },
            { preserveState: true, preserveScroll: true, replace: true },
        );
    }

    return (
        <AppLayout title="Team performance">
            <div className="flex flex-wrap items-end gap-3">
                <Field label="From">
                    <Input
                        type="date"
                        value={filters.from}
                        max={filters.to}
                        onChange={(event) => event.target.value && filter({ from: event.target.value })}
                    />
                </Field>
                <Field label="To">
                    <Input
                        type="date"
                        value={filters.to}
                        min={filters.from}
                        onChange={(event) => event.target.value && filter({ to: event.target.value })}
                    />
                </Field>
                <Field label="Team">
                    <Select
                        value={filters.team ?? ''}
                        onChange={(event) => filter({ team: Number(event.target.value) || null })}
                    >
                        <option value="">All teams</option>
                        {teams.map((team) => (
                            <option key={team.id} value={team.id}>
                                {team.name}
                            </option>
                        ))}
                    </Select>
                </Field>
                <Field label="Member">
                    <Select
                        value={filters.member ?? ''}
                        onChange={(event) => filter({ member: Number(event.target.value) || null })}
                    >
                        <option value="">Everyone</option>
                        {users.map((user) => (
                            <option key={user.id} value={user.id}>
                                {user.name}
                            </option>
                        ))}
                    </Select>
                </Field>
            </div>

            <dl className="grid grid-cols-2 gap-4 lg:grid-cols-5">
                <Stat label="Messages sent" value={total.messages.toLocaleString()} />
                <Stat label="Chats handled" value={total.chats.toLocaleString()} />
                <Stat label="Average first reply" value={formatDuration(total.first_reply_seconds)} />
                <Stat label="Chats assigned" value={total.assigned.toLocaleString()} />
                <Stat label="Chats passed on" value={total.passed_on.toLocaleString()} />
            </dl>

            <Card title="By person">
                {members.length === 0 ? (
                    <EmptyState title="Nobody matches these filters" />
                ) : (
                    <div className="overflow-x-auto">
                        <table className="w-full text-left text-sm">
                            <thead className="border-b border-slate-200 text-xs text-slate-500 uppercase">
                                <tr>
                                    <th className="py-2 pr-4 font-medium">Name</th>
                                    {[
                                        'Messages sent',
                                        'Chats handled',
                                        'Average first reply',
                                        'Assigned',
                                        'Passed on',
                                    ].map((label) => (
                                        <th key={label} className="py-2 pl-4 text-right font-medium">
                                            {label}
                                        </th>
                                    ))}
                                </tr>
                            </thead>
                            <tbody className="divide-y divide-slate-100">
                                {members.map((member) => (
                                    <tr key={member.id} className="tabular-nums">
                                        <td className="py-2.5 pr-4">
                                            {member.name}
                                            {member.former && <span className="text-slate-500"> (left)</span>}
                                        </td>
                                        <td className="py-2.5 pl-4 text-right">{member.messages.toLocaleString()}</td>
                                        <td className="py-2.5 pl-4 text-right">{member.chats.toLocaleString()}</td>
                                        <td className="py-2.5 pl-4 text-right">
                                            {formatDuration(member.first_reply_seconds)}
                                        </td>
                                        <td className="py-2.5 pl-4 text-right">{member.assigned.toLocaleString()}</td>
                                        <td className="py-2.5 pl-4 text-right">{member.passed_on.toLocaleString()}</td>
                                    </tr>
                                ))}
                            </tbody>
                        </table>
                    </div>
                )}
                <p className="mt-4 text-xs text-slate-500">
                    Only messages that a person wrote count, not automatic ones or broadcasts. The first reply is
                    measured from when a contact starts or reopens a chat.
                </p>
            </Card>

            <Card title={`Busiest hours (${timezone})`}>
                <Hours hours={hours} />
            </Card>
        </AppLayout>
    );
}

function Stat({ label, value }: { label: string; value: string }) {
    return (
        <div className="rounded-xl border border-slate-200 bg-white p-4 shadow-xs">
            <dt className="text-xs text-slate-500">{label}</dt>
            <dd className="mt-1 text-2xl font-semibold">{value}</dd>
        </div>
    );
}

function Hours({ hours }: { hours: number[] }) {
    const [active, setActive] = useState<number | null>(null);
    const most = Math.max(...hours);
    const busiest = hours.indexOf(most);

    if (most === 0) {
        return <EmptyState title="No messages in this period" />;
    }

    const shown = active ?? busiest;

    return (
        <div>
            <p className="mb-3 text-sm text-slate-600" aria-live="polite">
                <span className="font-semibold text-slate-900 tabular-nums">{hours[shown].toLocaleString()}</span>{' '}
                {hours[shown] === 1 ? 'message' : 'messages'} sent between {clock(shown)} and {clock(shown + 1)}
                {active === null && ', the busiest hour'}
            </p>
            <div className="flex h-40 border-b border-slate-300" onMouseLeave={() => setActive(null)}>
                {hours.map((messages, hour) => (
                    <button
                        key={hour}
                        type="button"
                        aria-label={`${clock(hour)}: ${messages} messages`}
                        onMouseEnter={() => setActive(hour)}
                        onFocus={() => setActive(hour)}
                        onBlur={() => setActive(null)}
                        className="flex h-full min-w-0 flex-1 cursor-default items-end px-px focus-visible:outline-2 focus-visible:outline-emerald-700"
                    >
                        <span
                            className={`block w-full rounded-t ${hour === shown ? 'bg-emerald-800' : 'bg-emerald-600'}`}
                            style={{ height: `${(messages / most) * 100}%`, minHeight: messages ? 2 : 0 }}
                        />
                    </button>
                ))}
            </div>
            <div className="mt-1 flex text-xs text-slate-500 tabular-nums" aria-hidden>
                {hours.map((_, hour) => (
                    <span key={hour} className="flex-1 text-center">
                        {hour % 3 === 0 && hour}
                    </span>
                ))}
            </div>
        </div>
    );
}

function clock(hour: number): string {
    return `${String(hour % 24).padStart(2, '0')}:00`;
}

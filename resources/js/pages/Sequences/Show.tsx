import { router } from '@inertiajs/react';
import { type FormEvent, type ReactNode, useState } from 'react';

import { whatsAppHandle } from '@/components/contacts';
import { EnrollmentBadge, statusLabels, stopReasons } from '@/components/sequences';
import { Badge, Button, Card, EmptyState, Input, LinkButton, Pagination, Select } from '@/components/ui';
import { useCompany } from '@/hooks/useCompany';
import AppLayout from '@/layouts/AppLayout';
import { type ContactList, type Paginator, type Tag, formatInTimezone } from '@/types';
import {
    type EnrollmentStatus,
    type Sequence,
    type SequenceEnrollment,
    type SequenceStep,
    type StepResults,
    describeRules,
    describeTiming,
} from '@/types/sequences';

interface Props {
    sequence: Sequence;
    steps: SequenceStep[];
    removed_steps: SequenceStep[];
    problems: Record<string, string>;
    results: Record<string, StepResults>;
    counts: Partial<Record<EnrollmentStatus, number>>;
    waiting: Record<string, number>;
    /** How many contacts could be added now, or `null` when that isn't possible. */
    matching: number | null;
    enrollments: Paginator<SequenceEnrollment>;
    filters: { search: string | null; status: EnrollmentStatus | null };
    lists: ContactList[];
    tags: Tag[];
    sends_left: number;
    daily_limit: number;
    timezone: string;
}

const statuses: EnrollmentStatus[] = ['active', 'finished', 'stopped'];
const noResults: StepResults = { queued: 0, sent: 0, delivered: 0, read: 0, failed: 0 };

export default function Show(props: Props) {
    const { sequence, steps, removed_steps, problems, results, counts, waiting, matching } = props;
    const { company, path } = useCompany();
    const url = path(`/sequences/${sequence.id}`);
    const people = (count: number) => `${count.toLocaleString()} ${count === 1 ? 'contact' : 'contacts'}`;
    const isUsed = statuses.some((status) => (counts[status] ?? 0) > 0);

    function pause() {
        if (
            confirm('Switch it off? Everyone in it keeps their place, and nobody joins until you switch it on again.')
        ) {
            router.delete(`${url}/activation`, { preserveScroll: true });
        }
    }

    function addMatching(count: number) {
        if (
            confirm(
                `Add ${people(count)} who already meet the start rules? They get every message of the sequence, which counts toward your sending limit.`,
            )
        ) {
            router.post(`${url}/enrollments`, {}, { preserveScroll: true });
        }
    }

    function destroy() {
        if (confirm('Delete this sequence, its results and everyone’s place in it?')) {
            router.delete(url);
        }
    }

    return (
        <AppLayout
            title={sequence.name}
            actions={
                <>
                    <Button variant="secondary" onClick={() => router.reload()}>
                        Refresh
                    </Button>
                    {company.can_manage && (
                        <>
                            {sequence.active ? (
                                <Button variant="secondary" onClick={pause}>
                                    Switch off
                                </Button>
                            ) : (
                                <Button onClick={() => router.post(`${url}/activation`, {}, { preserveScroll: true })}>
                                    Switch on
                                </Button>
                            )}
                            <LinkButton href={`${url}/edit`} variant="secondary">
                                Edit
                            </LinkButton>
                            <Button variant="secondary" onClick={destroy}>
                                Delete
                            </Button>
                        </>
                    )}
                </>
            }
        >
            {!sequence.active && (
                <Notice>
                    <strong>This sequence is off.</strong> Nobody joins it and nothing is sent.
                    {isUsed && ' When you switch it on, everyone waits only as long as they still had to.'}
                </Notice>
            )}
            {sequence.active && props.sends_left === 0 && (
                <Notice>
                    <strong>Your sending limit is used up.</strong> You can send {props.daily_limit.toLocaleString()}{' '}
                    template messages in any 24 hours. Whoever is due waits, and gets their message when there is room
                    again.
                </Notice>
            )}

            <div className="grid gap-4 sm:grid-cols-3">
                {statuses.map((status) => (
                    <div key={status} className="rounded-xl border border-slate-200 bg-white p-4 shadow-xs">
                        <p className="text-xs text-slate-500">{statusLabels[status]}</p>
                        <p className="mt-1 text-xl font-semibold tabular-nums">
                            {(counts[status] ?? 0).toLocaleString()}
                        </p>
                    </div>
                ))}
            </div>

            <Card title="Rules" actions={<Badge status={sequence.active ? 'active' : 'paused'} />}>
                <dl className="space-y-3 text-sm">
                    <Detail label="Joins when">{describeRules(sequence.start_rules, props)}</Detail>
                    <Detail label="Leaves when">
                        {[
                            'unsubscribes',
                            ...(sequence.stop_on_reply ? ['replies'] : []),
                            ...(sequence.stop_rules.conditions.length > 0
                                ? [describeRules(sequence.stop_rules, props)]
                                : []),
                        ].join(', or ')}
                    </Detail>
                    <Detail label="Joining again">
                        {sequence.can_rejoin ? 'Yes, after finishing or leaving' : 'No'}
                    </Detail>
                </dl>
                {company.can_manage && sequence.active && (
                    <div className="mt-4 border-t border-slate-100 pt-4 text-sm text-slate-600">
                        {matching === null ? (
                            'These rules only react to something being taken away, so there is nobody to add from before.'
                        ) : matching === 0 ? (
                            'Nobody else meets the start rules now.'
                        ) : (
                            <div className="flex flex-wrap items-center justify-between gap-3">
                                <span>
                                    {people(matching)} already {matching === 1 ? 'meets' : 'meet'} the start rules but{' '}
                                    {matching === 1 ? 'hasn’t' : 'haven’t'} joined.
                                </span>
                                <Button variant="secondary" onClick={() => addMatching(matching)}>
                                    Add {people(matching)}
                                </Button>
                            </div>
                        )}
                    </div>
                )}
            </Card>

            <Card title="Messages">
                <div className="overflow-x-auto">
                    <table className="w-full text-left text-sm">
                        <thead className="border-b border-slate-200 text-xs text-slate-500 uppercase">
                            <tr>
                                <th className="py-2 pr-4 font-medium">Message</th>
                                <th className="py-2 pr-4 font-medium">Waiting for it</th>
                                {['Sent', 'Delivered', 'Read', 'Failed'].map((label) => (
                                    <th key={label} className="py-2 pr-4 font-medium">
                                        {label}
                                    </th>
                                ))}
                            </tr>
                        </thead>
                        <tbody className="divide-y divide-slate-100">
                            {[...steps, ...removed_steps].map((step, index) => {
                                const isRemoved = index >= steps.length;
                                const result = results[step.id] ?? noResults;

                                return (
                                    <tr key={step.id} className="align-top">
                                        <td className="py-3 pr-4">
                                            <p className="font-medium">
                                                {!isRemoved && `${index + 1}. `}
                                                {step.message_template?.name ?? 'Deleted template'}
                                                {isRemoved && <span className="text-slate-500"> (removed)</span>}
                                            </p>
                                            {!isRemoved && (
                                                <p className="text-xs text-slate-500">
                                                    {describeTiming(step, index === 0)}
                                                </p>
                                            )}
                                            {!isRemoved && problems[step.id] && (
                                                <p className="mt-1 text-xs text-rose-600">
                                                    People wait here, because {problems[step.id]}
                                                </p>
                                            )}
                                        </td>
                                        <td className="py-3 pr-4 tabular-nums">
                                            {isRemoved ? '—' : (waiting[step.id] ?? 0).toLocaleString()}
                                        </td>
                                        <td className="py-3 pr-4 tabular-nums">
                                            {result.sent.toLocaleString()}
                                            {result.queued > 0 && (
                                                <span className="block text-xs text-slate-500">
                                                    {result.queued.toLocaleString()} on the way
                                                </span>
                                            )}
                                        </td>
                                        <Share value={result.delivered} of={result.sent} />
                                        <Share value={result.read} of={result.sent} />
                                        <td className="py-3 pr-4 tabular-nums">{result.failed.toLocaleString()}</td>
                                    </tr>
                                );
                            })}
                        </tbody>
                    </table>
                </div>
            </Card>

            <Card title="People">
                <People {...props} url={url} isUsed={isUsed} />
            </Card>
        </AppLayout>
    );
}

function People({
    sequence,
    steps,
    problems,
    enrollments,
    filters,
    timezone,
    url,
    isUsed,
}: Props & { url: string; isUsed: boolean }) {
    const { company } = useCompany();
    const [search, setSearch] = useState(filters.search ?? '');

    function filter(changed: Partial<Props['filters']>) {
        const chosen = Object.entries({ ...filters, search, ...changed }).filter((entry): entry is [string, string] =>
            Boolean(entry[1]),
        );
        router.get(`${url}?${new URLSearchParams(chosen)}`, undefined, { preserveState: true, preserveScroll: true });
    }

    function submit(event: FormEvent) {
        event.preventDefault();
        filter({});
    }

    function remove(enrollment: SequenceEnrollment) {
        if (confirm(`Remove ${enrollment.contact?.name} from this sequence? They get no more messages from it.`)) {
            router.delete(`${url}/enrollments/${enrollment.id}`, { preserveScroll: true });
        }
    }

    if (!isUsed) {
        return (
            <EmptyState title="Nobody has joined yet">
                {!sequence.active && 'Switch the sequence on to let people join.'}
            </EmptyState>
        );
    }

    return (
        <div className="space-y-4">
            <form onSubmit={submit} className="flex flex-wrap gap-2">
                <div className="w-56">
                    <Input
                        type="search"
                        aria-label="Search by name or number"
                        placeholder="Name or number"
                        value={search}
                        onChange={(event) => setSearch(event.target.value)}
                    />
                </div>
                <div className="w-40">
                    <Select
                        aria-label="Status"
                        value={filters.status ?? ''}
                        onChange={(event) =>
                            filter({ status: (event.target.value || null) as EnrollmentStatus | null })
                        }
                    >
                        <option value="">Everyone</option>
                        {statuses.map((status) => (
                            <option key={status} value={status}>
                                {statusLabels[status]}
                            </option>
                        ))}
                    </Select>
                </div>
                <Button type="submit" variant="secondary">
                    Search
                </Button>
            </form>

            {enrollments.data.length === 0 ? (
                <EmptyState title="Nobody matches these filters" />
            ) : (
                <div className="overflow-x-auto">
                    <table className="w-full text-left text-sm">
                        <thead className="border-b border-slate-200 text-xs text-slate-500 uppercase">
                            <tr>
                                <th className="py-2 pr-4 font-medium">Contact</th>
                                <th className="py-2 pr-4 font-medium">Status</th>
                                <th className="py-2 pr-4 font-medium">Next message</th>
                                <th className="py-2 pr-4 font-medium">Joined</th>
                                <th className="py-2 font-medium">
                                    <span className="sr-only">Actions</span>
                                </th>
                            </tr>
                        </thead>
                        <tbody className="divide-y divide-slate-100">
                            {enrollments.data.map((enrollment) => (
                                <tr key={enrollment.id} className="align-top">
                                    <td className="py-2.5 pr-4">
                                        <p className="font-medium">{enrollment.contact?.name}</p>
                                        <p className="text-xs text-slate-500">
                                            {enrollment.contact && whatsAppHandle(enrollment.contact)}
                                        </p>
                                    </td>
                                    <td className="py-2.5 pr-4">
                                        <EnrollmentBadge status={enrollment.status} />
                                        {enrollment.stop_reason && (
                                            <p className="mt-1 text-xs text-slate-500">
                                                {stopReasons[enrollment.stop_reason]}
                                            </p>
                                        )}
                                    </td>
                                    <td className="py-2.5 pr-4">
                                        <NextMessage
                                            enrollment={enrollment}
                                            steps={steps}
                                            problems={problems}
                                            isActive={sequence.active}
                                            timezone={timezone}
                                        />
                                    </td>
                                    <td className="py-2.5 pr-4 whitespace-nowrap text-slate-500">
                                        {formatInTimezone(enrollment.created_at, timezone)}
                                    </td>
                                    <td className="py-2.5 text-right">
                                        {company.can_manage && enrollment.status === 'active' && (
                                            <button
                                                onClick={() => remove(enrollment)}
                                                className="text-rose-600 hover:underline"
                                            >
                                                Remove
                                            </button>
                                        )}
                                    </td>
                                </tr>
                            ))}
                        </tbody>
                    </table>
                </div>
            )}

            <div className="flex flex-wrap items-center justify-between gap-3 text-sm text-slate-500">
                <span>
                    {enrollments.from ?? 0} to {enrollments.to ?? 0} of {enrollments.total.toLocaleString()}. Times are
                    in {timezone}.
                </span>
                <Pagination paginator={enrollments} />
            </div>
        </div>
    );
}

function NextMessage({
    enrollment,
    steps,
    problems,
    isActive,
    timezone,
}: {
    enrollment: SequenceEnrollment;
    steps: SequenceStep[];
    problems: Record<string, string>;
    isActive: boolean;
    timezone: string;
}) {
    if (enrollment.status !== 'active') {
        return <span className="text-slate-400">—</span>;
    }
    if (!isActive) {
        return <span className="text-slate-500">When the sequence is on again</span>;
    }
    const index = steps.findIndex((step) => step.id === enrollment.next_step_id);
    if (index === -1 || !enrollment.next_send_at) {
        return <span className="text-slate-500">Worked out within a minute</span>;
    }
    const isDue = new Date(enrollment.next_send_at) <= new Date();

    return (
        <>
            <p>
                {index + 1}. {steps[index].message_template?.name ?? 'Deleted template'}
            </p>
            <p className="text-xs text-slate-500">
                {isDue
                    ? problems[steps[index].id]
                        ? 'Waiting until the message is fixed'
                        : 'Due now'
                    : formatInTimezone(enrollment.next_send_at, timezone)}
            </p>
        </>
    );
}

function Share({ value, of }: { value: number; of: number }) {
    return (
        <td className="py-3 pr-4 tabular-nums">
            {value.toLocaleString()}
            {of > 0 && <span className="text-xs text-slate-500"> ({Math.round((value / of) * 100)}%)</span>}
        </td>
    );
}

function Notice({ children }: { children: ReactNode }) {
    return (
        <div className="rounded-xl border border-amber-200 bg-amber-50 px-5 py-4 text-sm text-amber-900">
            {children}
        </div>
    );
}

function Detail({ label, children }: { label: string; children: ReactNode }) {
    return (
        <div className="grid gap-1 sm:grid-cols-4">
            <dt className="text-slate-500">{label}</dt>
            <dd className="sm:col-span-3">{children}</dd>
        </div>
    );
}

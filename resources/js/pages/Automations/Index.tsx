import { Link, router } from '@inertiajs/react';
import { type ReactNode, useState } from 'react';

import { Card } from '@/components/ui';
import { useCompany } from '@/hooks/useCompany';
import AppLayout from '@/layouts/AppLayout';
import { type Automation, automationText, describeHours } from '@/types/automations';
import { summarize } from '@/types/messages';

interface Props {
    automations: Automation[];
    run_counts: Record<number, number>;
    contact_counts: Record<number, number>;
    timezone: string;
}

export default function Index({ automations, run_counts, contact_counts, timezone }: Props) {
    const { company, path } = useCompany();
    const office_hours = automations.find((automation) => automation.kind === 'out_of_office')?.office_hours;

    return (
        <AppLayout title="Automations">
            <div className="grid gap-4 lg:grid-cols-2">
                {automations.map((automation) => {
                    const { name, about } = automationText[automation.kind];

                    return (
                        <Card
                            key={automation.id}
                            title={name}
                            actions={<Switch automation={automation} disabled={!company.can_manage} />}
                        >
                            <div className="space-y-4 text-sm">
                                <p className="text-slate-500">{about}</p>
                                <Details automation={automation} hours={office_hours && describeHours(office_hours)}>
                                    {timezone}
                                </Details>
                                <p className="line-clamp-3 rounded-lg bg-slate-50 px-3 py-2 whitespace-pre-wrap text-slate-700">
                                    {automation.content ? (
                                        summarize(automation.content)
                                    ) : (
                                        <span className="text-slate-500">No message yet</span>
                                    )}
                                </p>
                                <div className="flex flex-wrap items-center gap-x-5 gap-y-1">
                                    <span className="text-slate-500">
                                        <Count value={run_counts[automation.id] ?? 0} one="run" many="runs" />
                                        {' · '}
                                        <Count
                                            value={contact_counts[automation.id] ?? 0}
                                            one="contact"
                                            many="contacts"
                                        />
                                    </span>
                                    <span className="ml-auto flex gap-4">
                                        <Link
                                            href={path(`/automations/${automation.id}`)}
                                            aria-label={`${name} log`}
                                            className="text-emerald-700 hover:underline"
                                        >
                                            Log
                                        </Link>
                                        {company.can_manage && (
                                            <Link
                                                href={path(`/automations/${automation.id}/edit`)}
                                                aria-label={`Edit ${name}`}
                                                className="text-emerald-700 hover:underline"
                                            >
                                                Edit
                                            </Link>
                                        )}
                                    </span>
                                </div>
                            </div>
                        </Card>
                    );
                })}
            </div>

            <Card title="Which message someone gets">
                <ol className="list-decimal space-y-2 pl-5 text-sm text-slate-600">
                    <li>
                        <b>Unsubscribe and re-subscribe words come first.</b> After unsubscribing, people get the
                        confirmation if it’s on, and nothing else from this page until they re-subscribe.
                    </li>
                    <li>
                        <b>Then your keyword auto-replies.</b> When one of them answers, the greeting and the out of
                        office message aren’t sent.
                    </li>
                    <li>
                        <b>When you’re closed, out of office goes before the greeting.</b> Someone new who writes while
                        you’re closed only gets the out of office message, and isn’t greeted later for that. If out of
                        office is off, they get the greeting at any hour.
                    </li>
                    <li>
                        <b>Slow reply looks at your team only.</b> Automatic answers don’t count, so someone who got one
                        can still get the slow reply.
                    </li>
                </ol>
                <p className="mt-4 text-sm text-slate-500">
                    WhatsApp allows these messages for 24 hours after someone last wrote. Later than that, nothing is
                    sent.
                </p>
            </Card>
        </AppLayout>
    );
}

function Details({
    automation,
    hours,
    children,
}: {
    automation: Automation;
    hours?: string | null;
    children: ReactNode;
}) {
    switch (automation.kind) {
        case 'greeting':
            return (
                <p>
                    {automation.quiet_days
                        ? `Sent again after ${plural(automation.quiet_days, 'day')} without a message from them.`
                        : 'Sent once to each person.'}
                </p>
            );
        case 'out_of_office':
            return (
                <p>
                    Open {hours} <span className="text-slate-500">({children})</span>
                </p>
            );
        case 'slow_reply':
            return (
                <p>
                    Sent after {plural(automation.wait_minutes ?? 0, 'minute')},{' '}
                    {automation.during_office_hours ? 'only while you’re open.' : 'at any hour.'}
                </p>
            );
        default:
            return (
                <p>
                    {automation.keywords.length > 0
                        ? `Words: ${automation.keywords.join(', ')}. They always work; the switch is for the confirmation.`
                        : 'No words, so people can’t do this themselves.'}
                </p>
            );
    }
}

function Switch({ automation, disabled }: { automation: Automation; disabled: boolean }) {
    const { path } = useCompany();
    const [saving, setSaving] = useState(false);
    const on = automation.active_since !== null;
    const { name } = automationText[automation.kind];
    const label = ['opt_out', 'opt_in'].includes(automation.kind) ? `${name} confirmation` : name;

    function toggle() {
        router.visit(path(`/automations/${automation.id}/activation`), {
            method: on ? 'delete' : 'post',
            preserveScroll: true,
            onStart: () => setSaving(true),
            onFinish: () => setSaving(false),
        });
    }

    return (
        <span className="flex items-center gap-2 text-xs text-slate-500">
            {on ? 'On' : 'Off'}
            <button
                type="button"
                role="switch"
                aria-checked={on}
                aria-label={label}
                disabled={disabled || saving}
                onClick={toggle}
                className={`relative h-5 w-9 rounded-full transition focus-visible:outline-2 focus-visible:outline-offset-2 focus-visible:outline-emerald-600 disabled:cursor-not-allowed disabled:opacity-60 ${on ? 'bg-emerald-600' : 'bg-slate-300'}`}
            >
                <span
                    className={`absolute top-0.5 left-0.5 size-4 rounded-full bg-white shadow-xs transition ${on ? 'translate-x-4' : ''}`}
                />
            </button>
        </span>
    );
}

function Count({ value, one, many }: { value: number; one: string; many: string }) {
    return (
        <>
            <span className="tabular-nums">{value.toLocaleString()}</span> {value === 1 ? one : many}
        </>
    );
}

function plural(count: number, noun: string): string {
    return `${count} ${noun}${count === 1 ? '' : 's'}`;
}

import { Link, router } from '@inertiajs/react';

import { Card, EmptyState, LinkButton, Pagination, Select } from '@/components/ui';
import { useCompany } from '@/hooks/useCompany';
import AppLayout from '@/layouts/AppLayout';
import { formatDate } from '@/types';
import {
    type Chatbot,
    type Flow,
    type SessionPage,
    type SessionStatus,
    type Totals,
    describe,
    outputLabel,
    sessionLabels,
    stepName,
} from '@/types/chatbots';

interface StepResult {
    step: string;
    kind: string;
    visits: number;
    outcomes: [string, number][];
    errors: number;
    present: number;
    abandoned: number;
}

interface Problem {
    session_id: number;
    contact: string;
    step: string;
    error: string;
    at: string;
}

interface Props {
    chatbot: Chatbot;
    sessions: SessionPage;
    steps: StepResult[];
    problems: Problem[];
    totals: Totals;
    flow: Flow;
    status: SessionStatus | null;
}

export default function Show({ chatbot, sessions, steps, problems, totals, flow, status }: Props) {
    const { path } = useCompany();
    const base = path(`/chatbots/${chatbot.id}`);
    // Steps that are no longer in the live version come last...
    const place = (key: string) => flow.steps.findIndex((step) => step.key === key) + 1 || flow.steps.length + 1;
    const inOrder = [...steps].sort((a, b) => place(a.step) - place(b.step));

    return (
        <AppLayout
            title={`${chatbot.name}: results`}
            actions={
                <LinkButton variant="secondary" href={`${base}/edit`}>
                    Edit chatbot
                </LinkButton>
            }
        >
            <dl className="grid gap-4 sm:grid-cols-3">
                <Total label="In progress" value={totals.in_progress} />
                <Total label="Finished" value={totals.finished} />
                <Total label="Contacts" value={totals.contacts} />
            </dl>

            <Card title="Steps">
                {steps.length === 0 ? (
                    <EmptyState title="Nobody has talked to this chatbot yet" />
                ) : (
                    <div className="overflow-x-auto">
                        <table className="w-full text-left text-sm">
                            <thead className="border-b border-slate-200 text-xs text-slate-500 uppercase">
                                <tr>
                                    <th className="py-2 pr-4 font-medium">Step</th>
                                    <th className="py-2 pr-4 font-medium">Reached</th>
                                    <th className="py-2 pr-4 font-medium">Went on to</th>
                                    <th className="py-2 pr-4 font-medium">There now</th>
                                    <th className="py-2 pr-4 font-medium">Stopped answering</th>
                                    <th className="py-2 font-medium">Errors</th>
                                </tr>
                            </thead>
                            <tbody className="divide-y divide-slate-100">
                                {inOrder.map((result) => {
                                    const step = flow.steps.find((item) => item.key === result.step);

                                    return (
                                        <tr key={result.step}>
                                            <td className="max-w-xs py-2.5 pr-4">
                                                <p className="font-medium">{stepName(flow, result.step)}</p>
                                                {step && (
                                                    <p className="truncate text-xs text-slate-500">
                                                        {describe(step.action)}
                                                    </p>
                                                )}
                                            </td>
                                            <td className="py-2.5 pr-4 tabular-nums">{result.visits}</td>
                                            <td className="py-2.5 pr-4 text-slate-600">
                                                {result.outcomes.map(([name, count]) => (
                                                    <p key={name}>
                                                        {outputLabel(step, name)}:{' '}
                                                        <span className="tabular-nums">{count}</span>
                                                    </p>
                                                ))}
                                            </td>
                                            <td className="py-2.5 pr-4 tabular-nums">{result.present}</td>
                                            <td className="py-2.5 pr-4 tabular-nums">
                                                {result.abandoned > 0 ? (
                                                    <span className="font-medium text-amber-700">
                                                        {result.abandoned} (
                                                        {Math.round((result.abandoned / result.visits) * 100)}%)
                                                    </span>
                                                ) : (
                                                    0
                                                )}
                                            </td>
                                            <td
                                                className={`py-2.5 tabular-nums ${result.errors > 0 ? 'font-medium text-rose-600' : ''}`}
                                            >
                                                {result.errors}
                                            </td>
                                        </tr>
                                    );
                                })}
                            </tbody>
                        </table>
                    </div>
                )}
            </Card>

            {problems.length > 0 && (
                <Card title="Latest errors">
                    <ul className="divide-y divide-slate-100 text-sm">
                        {problems.map((problem, index) => (
                            <li key={index} className="py-2.5">
                                <Link
                                    href={`${base}/sessions/${problem.session_id}`}
                                    className="font-medium text-emerald-700 hover:underline"
                                >
                                    {problem.contact}
                                </Link>
                                <span className="text-slate-500">
                                    {' '}
                                    · {stepName(flow, problem.step)} · {formatDate(problem.at)}
                                </span>
                                <p className="text-rose-600">{problem.error}</p>
                            </li>
                        ))}
                    </ul>
                </Card>
            )}

            <Card
                title="Conversations"
                actions={
                    <div className="w-56">
                        <Select
                            aria-label="Show conversations that are"
                            value={status ?? ''}
                            onChange={(event) =>
                                router.get(base, event.target.value ? { status: event.target.value } : {}, {
                                    preserveScroll: true,
                                    preserveState: true,
                                })
                            }
                        >
                            <option value="">All</option>
                            {Object.entries(sessionLabels).map(([value, label]) => (
                                <option key={value} value={value}>
                                    {label}
                                </option>
                            ))}
                        </Select>
                    </div>
                }
            >
                {sessions.data.length === 0 ? (
                    <EmptyState title="No conversations here" />
                ) : (
                    <ul className="divide-y divide-slate-100 text-sm">
                        {sessions.data.map((session) => (
                            <li key={session.id}>
                                <Link
                                    href={`${base}/sessions/${session.id}`}
                                    className="flex flex-wrap items-center justify-between gap-2 py-2.5 hover:bg-slate-50"
                                >
                                    <span className="font-medium">{session.contact.name}</span>
                                    <span className="text-slate-500">
                                        {sessionLabels[session.status]} · {formatDate(session.created_at)}
                                    </span>
                                </Link>
                            </li>
                        ))}
                    </ul>
                )}
                <Pagination paginator={sessions} />
            </Card>
        </AppLayout>
    );
}

function Total({ label, value }: { label: string; value: number }) {
    return (
        <div className="rounded-xl border border-slate-200 bg-white p-5 shadow-xs">
            <dt className="text-sm text-slate-500">{label}</dt>
            <dd className="mt-1 text-2xl font-semibold tabular-nums">{value}</dd>
        </div>
    );
}

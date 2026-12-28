import { Link } from '@inertiajs/react';

import { Badge, Card, EmptyState, LinkButton } from '@/components/ui';
import { useCompany } from '@/hooks/useCompany';
import AppLayout from '@/layouts/AppLayout';
import type { Trigger } from '@/types';

const audiences = {
    request: 'People named in the request',
    contact: 'One contact',
    list: 'A contact list',
};

export default function Index({ triggers }: { triggers: Trigger[] }) {
    const { path } = useCompany();

    return (
        <AppLayout
            title="Triggered messages"
            actions={<LinkButton href={path('/triggers/create')}>New notification</LinkButton>}
        >
            <Card>
                <p className="mb-4 text-sm text-slate-500">
                    Each notification has its own secret URL. When another system posts to it, the chosen template goes
                    out.
                </p>
                {triggers.length === 0 ? (
                    <EmptyState title="No notifications yet">
                        Create one for order updates, appointment reminders or internal alerts.
                    </EmptyState>
                ) : (
                    <div className="overflow-x-auto">
                        <table className="w-full text-left text-sm">
                            <thead className="border-b border-slate-200 text-xs text-slate-500 uppercase">
                                <tr>
                                    <th className="py-2 pr-4 font-medium">Title</th>
                                    <th className="py-2 pr-4 font-medium">Template</th>
                                    <th className="py-2 pr-4 font-medium">Goes to</th>
                                    <th className="py-2 pr-4 font-medium">Requests</th>
                                    <th className="py-2 font-medium">Status</th>
                                </tr>
                            </thead>
                            <tbody className="divide-y divide-slate-100">
                                {triggers.map((trigger) => (
                                    <tr key={trigger.id}>
                                        <td className="py-2.5 pr-4">
                                            <Link
                                                href={path(`/triggers/${trigger.id}`)}
                                                className="font-medium text-emerald-700 hover:underline"
                                            >
                                                {trigger.title}
                                            </Link>
                                        </td>
                                        <td className="py-2.5 pr-4 text-slate-600">
                                            {trigger.message_template?.name ?? 'Deleted'}
                                        </td>
                                        <td className="py-2.5 pr-4 text-slate-600">{audiences[trigger.audience]}</td>
                                        <td className="py-2.5 pr-4 text-slate-600 tabular-nums">
                                            {trigger.trigger_requests_count ?? 0}
                                        </td>
                                        <td className="py-2.5">
                                            <Badge status={trigger.active ? 'active' : 'paused'} />
                                        </td>
                                    </tr>
                                ))}
                            </tbody>
                        </table>
                    </div>
                )}
            </Card>
        </AppLayout>
    );
}

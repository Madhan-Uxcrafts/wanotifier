import { Link } from '@inertiajs/react';
import { useState } from 'react';

import { Badge, Button, Card, EmptyState } from '@/components/ui';
import { useCompany } from '@/hooks/useCompany';
import AppLayout from '@/layouts/AppLayout';
import type { Webhook } from '@/types';

import { WebhookDialog } from './WebhookDialog';

export default function Index({ webhooks }: { webhooks: Webhook[] }) {
    const { path } = useCompany();
    const [adding, setAdding] = useState(false);

    return (
        <AppLayout title="Webhooks" actions={<Button onClick={() => setAdding(true)}>New webhook</Button>}>
            {adding && <WebhookDialog onClose={() => setAdding(false)} />}

            <Card>
                <p className="mb-4 text-sm text-slate-500">
                    We post each event to your address as JSON. The{' '}
                    <Link href={path('/integrations/api#webhooks')} className="text-emerald-700 hover:underline">
                        API guide
                    </Link>{' '}
                    shows what an event looks like and how to check its signature.
                </p>
                {webhooks.length === 0 ? (
                    <EmptyState title="No webhooks yet">
                        Add one to hear about new messages without asking for them.
                    </EmptyState>
                ) : (
                    <div className="overflow-x-auto">
                        <table className="w-full text-left text-sm">
                            <thead className="border-b border-slate-200 text-xs text-slate-500 uppercase">
                                <tr>
                                    <th className="py-2 pr-4 font-medium">Address</th>
                                    <th className="py-2 pr-4 font-medium">Events</th>
                                    <th className="py-2 font-medium">Status</th>
                                </tr>
                            </thead>
                            <tbody className="divide-y divide-slate-100">
                                {webhooks.map((webhook) => (
                                    <tr key={webhook.id}>
                                        <td className="max-w-md truncate py-2.5 pr-4">
                                            <Link
                                                href={path(`/webhooks/${webhook.id}`)}
                                                className="font-medium text-emerald-700 hover:underline"
                                            >
                                                {webhook.url}
                                            </Link>
                                        </td>
                                        <td className="py-2.5 pr-4 text-slate-500">{webhook.events.join(', ')}</td>
                                        <td className="py-2.5">
                                            <Badge status={webhook.active ? 'active' : 'paused'} />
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

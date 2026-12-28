import { router } from '@inertiajs/react';
import { useState } from 'react';

import { CodeBlock, prettyJson } from '@/components/code';
import { Badge, Button, Card, EmptyState, Pagination } from '@/components/ui';
import { useCompany } from '@/hooks/useCompany';
import AppLayout from '@/layouts/AppLayout';
import { type Paginator, type Webhook, type WebhookDelivery, formatDate } from '@/types';

import { WebhookDialog } from './WebhookDialog';

interface Props {
    webhook: Webhook;
    has_secret: boolean;
    deliveries: Paginator<WebhookDelivery>;
}

export default function Show({ webhook, has_secret, deliveries }: Props) {
    const { path } = useCompany();
    const [editing, setEditing] = useState(false);

    function destroy() {
        if (confirm('Delete this webhook and its delivery log?')) {
            router.delete(path(`/webhooks/${webhook.id}`));
        }
    }

    function retry(delivery: WebhookDelivery) {
        router.post(path(`/webhooks/${webhook.id}/deliveries/${delivery.id}/retry`), {}, { preserveScroll: true });
    }

    return (
        <AppLayout
            title="Webhook"
            actions={
                <>
                    <Button onClick={() => setEditing(true)}>Edit</Button>
                    <Button variant="secondary" onClick={() => router.reload({ only: ['deliveries'] })}>
                        Refresh
                    </Button>
                    <Button variant="secondary" onClick={destroy}>
                        Delete
                    </Button>
                </>
            }
        >
            {editing && <WebhookDialog webhook={webhook} hasSecret={has_secret} onClose={() => setEditing(false)} />}

            <Card>
                <dl className="grid gap-4 text-sm sm:grid-cols-2">
                    <div>
                        <dt className="text-slate-500">Address</dt>
                        <dd className="font-medium break-all">{webhook.url}</dd>
                    </div>
                    <div>
                        <dt className="text-slate-500">Events</dt>
                        <dd>{webhook.events.join(', ')}</dd>
                    </div>
                    <div>
                        <dt className="text-slate-500">Signature</dt>
                        <dd>{has_secret ? 'Signed with your secret' : 'Not signed'}</dd>
                    </div>
                    <div>
                        <dt className="text-slate-500">Status</dt>
                        <dd>
                            <Badge status={webhook.active ? 'active' : 'paused'} />
                        </dd>
                    </div>
                </dl>
            </Card>

            <Card title="Deliveries of the last 30 days">
                {deliveries.data.length === 0 ? (
                    <EmptyState title="Nothing sent yet">Events appear here as soon as they happen.</EmptyState>
                ) : (
                    <div className="space-y-4">
                        <ul className="divide-y divide-slate-100 text-sm">
                            {deliveries.data.map((delivery) => (
                                <li key={delivery.id} className="space-y-2 py-3">
                                    <div className="flex flex-wrap items-center gap-x-4 gap-y-1">
                                        <Badge status={delivery.status} />
                                        <span className="font-medium">{delivery.event}</span>
                                        <span className="text-slate-500">{formatDate(delivery.created_at)}</span>
                                        <span className="text-slate-500">
                                            {delivery.attempts === 1 ? '1 attempt' : `${delivery.attempts} attempts`}
                                        </span>
                                        {delivery.status === 'failed' && (
                                            <button
                                                onClick={() => retry(delivery)}
                                                className="ml-auto text-emerald-700 hover:underline"
                                            >
                                                Send again
                                            </button>
                                        )}
                                    </div>
                                    {delivery.error && <p className="text-xs text-rose-600">{delivery.error}</p>}
                                    <details>
                                        <summary className="cursor-pointer text-xs text-slate-500">
                                            What was sent
                                        </summary>
                                        <div className="mt-2">
                                            <CodeBlock>{prettyJson(delivery.payload)}</CodeBlock>
                                        </div>
                                    </details>
                                </li>
                            ))}
                        </ul>
                        <Pagination paginator={deliveries} />
                    </div>
                )}
            </Card>
        </AppLayout>
    );
}

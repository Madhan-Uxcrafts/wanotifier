import { router } from '@inertiajs/react';

import { CodeBlock, CopyField, prettyJson } from '@/components/code';
import { whatsAppHandle } from '@/components/contacts';
import { Badge, Button, Card, EmptyState, LinkButton, Pagination } from '@/components/ui';
import { useCompany } from '@/hooks/useCompany';
import AppLayout from '@/layouts/AppLayout';
import {
    type Contact,
    type ContactList,
    type MessageTemplate,
    type Paginator,
    type Trigger,
    type TriggerRequest,
    formatDate,
    variableCount,
} from '@/types';

interface Props {
    trigger: Trigger;
    url: string;
    template: MessageTemplate | null;
    contact: Contact | null;
    list: ContactList | null;
    requests: Paginator<TriggerRequest>;
}

/** A request the notification understands: the saved sample, or one in the standard shape. */
function exampleRequest(trigger: Trigger, template: MessageTemplate | null): string {
    if (trigger.sample) {
        return prettyJson(trigger.sample);
    }
    const variables = Array.from(
        { length: template ? variableCount(template.body) : 0 },
        (_, index) => `Value ${index + 1}`,
    );
    const example =
        trigger.audience === 'request'
            ? { recipients: [{ phone: '+919876543210', name: 'Asha Rao', tags: ['customer'], variables }] }
            : { variables };

    return JSON.stringify(example, null, 2);
}

export default function Show({ trigger, url, template, contact, list, requests }: Props) {
    const { path } = useCompany();
    const example = exampleRequest(trigger, template);

    function replaceUrl() {
        if (confirm('Replace the URL? Every system that calls the old one stops working until you update it.')) {
            router.post(path(`/triggers/${trigger.id}/token`));
        }
    }

    function destroy() {
        if (confirm('Delete this notification and its log? Its URL stops working.')) {
            router.delete(path(`/triggers/${trigger.id}`));
        }
    }

    function goesTo() {
        switch (trigger.audience) {
            case 'request':
                return 'People named in the request';
            case 'contact':
                return contact ? `${contact.name} (${whatsAppHandle(contact)})` : 'A contact that was deleted';
            case 'list':
                return list ? `Everyone subscribed in ${list.name}` : 'A list that was deleted';
        }
    }

    return (
        <AppLayout
            title={trigger.title}
            actions={
                <>
                    <LinkButton href={path(`/triggers/${trigger.id}/edit`)}>Edit</LinkButton>
                    <Button variant="secondary" onClick={() => router.reload({ only: ['requests'] })}>
                        Refresh
                    </Button>
                    <Button variant="secondary" onClick={destroy}>
                        Delete
                    </Button>
                </>
            }
        >
            <Card title="Details">
                <dl className="grid gap-4 text-sm sm:grid-cols-4">
                    <div>
                        <dt className="text-slate-500">Status</dt>
                        <dd>
                            <Badge status={trigger.active ? 'active' : 'paused'} />
                        </dd>
                    </div>
                    <div>
                        <dt className="text-slate-500">Template</dt>
                        <dd>{template ? template.name : 'Deleted'}</dd>
                    </div>
                    <div>
                        <dt className="text-slate-500">Goes to</dt>
                        <dd>{goesTo()}</dd>
                    </div>
                    <div>
                        <dt className="text-slate-500">Delay</dt>
                        <dd>{trigger.delay_minutes === 0 ? 'None' : `${trigger.delay_minutes} minutes`}</dd>
                    </div>
                </dl>
            </Card>

            <Card
                title="Secret URL"
                actions={
                    <button onClick={replaceUrl} className="text-sm text-rose-600 hover:underline">
                        Replace URL
                    </button>
                }
            >
                <p className="mb-3 text-sm text-slate-600">
                    Anyone who has this URL can send this notification, so share it only with the system that calls it.
                </p>
                <CopyField label="Secret URL" value={url} />
                <p className="mt-5 mb-2 text-sm font-medium text-slate-700">Example call</p>
                <CodeBlock>
                    {`curl -X POST '${url}' \\\n  -H 'Content-Type: application/json' \\\n  -H 'Idempotency-Key: order-1042-shipped' \\\n  -d '${example.replaceAll("'", "'\\''")}'`}
                </CodeBlock>
            </Card>

            <Card title="Requests of the last 30 days">
                {requests.data.length === 0 ? (
                    <EmptyState title="No requests yet">Each call to the URL appears here with its result.</EmptyState>
                ) : (
                    <div className="space-y-4">
                        <ul className="divide-y divide-slate-100 text-sm">
                            {requests.data.map((request) => (
                                <li key={request.id} className="space-y-2 py-3">
                                    <div className="flex flex-wrap items-center gap-x-4 gap-y-1">
                                        <Badge status={request.status} />
                                        <span className="text-slate-500">{formatDate(request.created_at)}</span>
                                        {!request.error && (
                                            <span>
                                                {request.queued} queued, {request.skipped} skipped
                                            </span>
                                        )}
                                        {request.idempotency_key && (
                                            <code className="text-xs text-slate-500">{request.idempotency_key}</code>
                                        )}
                                    </div>
                                    {request.error && <p className="text-xs text-rose-600">{request.error}</p>}
                                    <details>
                                        <summary className="cursor-pointer text-xs text-slate-500">Details</summary>
                                        <div className="mt-2 space-y-2">
                                            {request.results.length > 0 && (
                                                <ul className="text-xs text-slate-600">
                                                    {request.results.map((result, index) => (
                                                        <li key={index}>
                                                            {result.phone || 'No number'}: {result.skipped ?? 'Queued'}
                                                        </li>
                                                    ))}
                                                </ul>
                                            )}
                                            <CodeBlock>{prettyJson(request.payload)}</CodeBlock>
                                        </div>
                                    </details>
                                </li>
                            ))}
                        </ul>
                        <Pagination paginator={requests} />
                    </div>
                )}
            </Card>
        </AppLayout>
    );
}

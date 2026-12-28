import { router } from '@inertiajs/react';

import { Badge, Button, Card, EmptyState, MessagePreview } from '@/components/ui';
import { useCompany } from '@/hooks/useCompany';
import AppLayout from '@/layouts/AppLayout';
import {
    type Campaign,
    type ContactList,
    type Message,
    type MessageStatus,
    type MessageTemplate,
    type SmartSegment,
    formatDate,
    renderBody,
} from '@/types';

interface Props {
    campaign: Campaign;
    template: MessageTemplate;
    lists: ContactList[];
    segments: SmartSegment[];
    counts: Record<Exclude<MessageStatus, 'received'>, number>;
    messages: Message[];
    sends_left: number;
    daily_limit: number;
}

export default function Show({
    campaign,
    template,
    lists,
    segments,
    counts,
    messages,
    sends_left,
    daily_limit,
}: Props) {
    const { company, path } = useCompany();
    const total = Object.values(counts).reduce((sum, count) => sum + count, 0);
    const listNames = [...lists, ...segments].map((audience) => audience.name).join(', ');

    function launch() {
        if (confirm('Send this broadcast now? Messages can’t be recalled once they go out.')) {
            router.post(path(`/campaigns/${campaign.id}/launch`));
        }
    }

    function destroy() {
        if (confirm('Delete this broadcast and its delivery report?')) {
            router.delete(path(`/campaigns/${campaign.id}`));
        }
    }

    return (
        <AppLayout
            title={campaign.title}
            actions={
                <>
                    {company.can_manage && !campaign.launched_at && <Button onClick={launch}>Send now</Button>}
                    {campaign.launched_at && (
                        <Button variant="secondary" onClick={() => router.reload({ only: ['counts', 'messages'] })}>
                            Refresh
                        </Button>
                    )}
                    {company.can_manage && (
                        <Button variant="secondary" onClick={destroy}>
                            Delete
                        </Button>
                    )}
                </>
            }
        >
            {!campaign.launched_at && (
                <p className="text-sm text-slate-600">
                    {company.name} can send {sends_left.toLocaleString()} more template messages now. Its limit is{' '}
                    {daily_limit.toLocaleString()} in any 24 hours.
                </p>
            )}

            <div className="grid gap-4 sm:grid-cols-3 lg:grid-cols-6">
                <div className="rounded-xl border border-slate-200 bg-white p-4 shadow-xs">
                    <p className="text-xs text-slate-500">Recipients</p>
                    <p className="mt-1 text-xl font-semibold tabular-nums">{total}</p>
                </div>
                {(Object.keys(counts) as (keyof typeof counts)[]).map((status) => (
                    <div key={status} className="rounded-xl border border-slate-200 bg-white p-4 shadow-xs">
                        <p className="text-xs text-slate-500 capitalize">{status}</p>
                        <p className="mt-1 text-xl font-semibold tabular-nums">{counts[status]}</p>
                    </div>
                ))}
            </div>

            <div className="grid gap-6 lg:grid-cols-3">
                <div className="lg:col-span-2">
                    <Card title="Delivery report">
                        {messages.length === 0 ? (
                            <EmptyState
                                title={
                                    campaign.launched_at ? 'No subscribed contacts were in these lists' : 'Not sent yet'
                                }
                            >
                                {!campaign.launched_at && `It will go to the subscribed contacts in: ${listNames}.`}
                            </EmptyState>
                        ) : (
                            <table className="w-full text-left text-sm">
                                <thead className="border-b border-slate-200 text-xs text-slate-500 uppercase">
                                    <tr>
                                        <th className="py-2 pr-4 font-medium">Contact</th>
                                        <th className="py-2 pr-4 font-medium">Status</th>
                                        <th className="py-2 font-medium">Queued</th>
                                    </tr>
                                </thead>
                                <tbody className="divide-y divide-slate-100">
                                    {messages.map((message) => (
                                        <tr key={message.id}>
                                            <td className="py-2.5 pr-4">
                                                <p className="font-medium">{message.contact?.name}</p>
                                                <p className="text-xs text-slate-500">+{message.contact?.phone}</p>
                                            </td>
                                            <td className="py-2.5 pr-4">
                                                <Badge status={message.status} />
                                                {message.error && (
                                                    <p className="mt-1 text-xs text-rose-600">{message.error}</p>
                                                )}
                                            </td>
                                            <td className="py-2.5 text-slate-500">{formatDate(message.created_at)}</td>
                                        </tr>
                                    ))}
                                </tbody>
                            </table>
                        )}
                    </Card>
                </div>

                <Card title="Message">
                    <MessagePreview
                        header={template.header_text}
                        body={renderBody(template.body, campaign.body_params)}
                        footer={template.footer}
                        buttons={template.buttons}
                    />
                    <dl className="mt-4 space-y-1 text-sm">
                        <div className="flex justify-between gap-4">
                            <dt className="text-slate-500">Template</dt>
                            <dd>{template.name}</dd>
                        </div>
                        <div className="flex justify-between gap-4">
                            <dt className="text-slate-500">Lists</dt>
                            <dd className="text-right">{listNames}</dd>
                        </div>
                        <div className="flex justify-between gap-4">
                            <dt className="text-slate-500">Sent</dt>
                            <dd>{formatDate(campaign.launched_at)}</dd>
                        </div>
                    </dl>
                </Card>
            </div>
        </AppLayout>
    );
}

import { Link } from '@inertiajs/react';

import { Badge, Card, EmptyState, LinkButton } from '@/components/ui';
import { useCompany } from '@/hooks/useCompany';
import AppLayout from '@/layouts/AppLayout';
import { type Campaign, formatDate } from '@/types';

interface Props {
    stats: {
        contacts: number;
        subscribed: number;
        approved_templates: number;
        sent: number;
        delivered: number;
        read: number;
        failed: number;
        received: number;
        open_conversations: number;
    };
    campaigns: Campaign[];
}

export default function Dashboard({ stats, campaigns }: Props) {
    const { company, path } = useCompany();
    const tiles = [
        { label: 'Contacts', value: stats.contacts, detail: `${stats.subscribed} subscribed` },
        { label: 'Approved templates', value: stats.approved_templates },
        { label: 'Messages sent', value: stats.sent, detail: `${stats.failed} failed` },
        { label: 'Delivered', value: stats.delivered, detail: `${stats.read} read` },
        { label: 'Replies received', value: stats.received, detail: `${stats.open_conversations} open chats` },
    ];

    return (
        <AppLayout
            title="Dashboard"
            actions={company.can_manage && <LinkButton href={path('/campaigns/create')}>New broadcast</LinkButton>}
        >
            <div className="grid gap-4 sm:grid-cols-2 lg:grid-cols-5">
                {tiles.map((tile) => (
                    <div key={tile.label} className="rounded-xl border border-slate-200 bg-white p-5 shadow-xs">
                        <p className="text-sm text-slate-500">{tile.label}</p>
                        <p className="mt-1 text-2xl font-semibold tabular-nums">{tile.value.toLocaleString()}</p>
                        {tile.detail && <p className="mt-1 text-xs text-slate-500">{tile.detail}</p>}
                    </div>
                ))}
            </div>

            <Card
                title="Recent broadcasts"
                actions={
                    <Link href={path('/campaigns')} className="text-sm text-emerald-700 hover:underline">
                        View all
                    </Link>
                }
            >
                {campaigns.length === 0 ? (
                    <EmptyState title="No broadcasts yet">
                        Create a template, get it approved, then send it to a contact list.
                    </EmptyState>
                ) : (
                    <ul className="divide-y divide-slate-100">
                        {campaigns.map((campaign) => (
                            <li key={campaign.id} className="flex items-center justify-between gap-4 py-3">
                                <div>
                                    <Link
                                        href={path(`/campaigns/${campaign.id}`)}
                                        className="font-medium hover:underline"
                                    >
                                        {campaign.title}
                                    </Link>
                                    <p className="text-xs text-slate-500">
                                        {campaign.message_template?.name} · {campaign.messages_count ?? 0} messages
                                    </p>
                                </div>
                                <div className="text-right text-xs text-slate-500">
                                    <Badge status={campaign.launched_at ? 'sent' : 'draft'} />
                                    <p className="mt-1">{formatDate(campaign.launched_at ?? campaign.created_at)}</p>
                                </div>
                            </li>
                        ))}
                    </ul>
                )}
            </Card>
        </AppLayout>
    );
}

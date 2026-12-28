import { Link } from '@inertiajs/react';

import { Badge, Card, EmptyState, LinkButton } from '@/components/ui';
import { useCompany } from '@/hooks/useCompany';
import AppLayout from '@/layouts/AppLayout';
import { type Campaign, formatDate } from '@/types';

export default function Index({ campaigns }: { campaigns: Campaign[] }) {
    const { company, path } = useCompany();
    return (
        <AppLayout
            title="Broadcasts"
            actions={company.can_manage && <LinkButton href={path('/campaigns/create')}>New broadcast</LinkButton>}
        >
            <Card>
                {campaigns.length === 0 ? (
                    <EmptyState title="No broadcasts yet">
                        Send an approved template to one or more contact lists.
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
                                    <Badge status={campaign.launched_at ? 'sent' : 'not sent'} />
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

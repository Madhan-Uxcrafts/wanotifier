import { Link } from '@inertiajs/react';

import { Badge, Card, EmptyState, LinkButton } from '@/components/ui';
import { useCompany } from '@/hooks/useCompany';
import AppLayout from '@/layouts/AppLayout';
import { type Campaign, campaignState, formatDate, formatInTimezone } from '@/types';

export default function Index({ campaigns, timezone }: { campaigns: Campaign[]; timezone: string }) {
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
                                    {campaign.launch_error && (
                                        <p className="mt-1 text-xs text-rose-600">{campaign.launch_error}</p>
                                    )}
                                </div>
                                <div className="text-right text-xs text-slate-500">
                                    <Badge status={campaignState(campaign)} />
                                    <p className="mt-1">
                                        {!campaign.launched_at && campaign.scheduled_at
                                            ? formatInTimezone(campaign.scheduled_at, timezone)
                                            : formatDate(campaign.launched_at ?? campaign.created_at)}
                                    </p>
                                </div>
                            </li>
                        ))}
                    </ul>
                )}
            </Card>
        </AppLayout>
    );
}

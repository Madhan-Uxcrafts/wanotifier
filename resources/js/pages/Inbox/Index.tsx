import { Link, router, usePoll } from '@inertiajs/react';
import { type FormEvent, useState } from 'react';

import { Card, EmptyState, Input, Pagination, TagPill } from '@/components/ui';
import { useCompany } from '@/hooks/useCompany';
import AppLayout from '@/layouts/AppLayout';
import { type Conversation, type Paginator, formatTime } from '@/types';

type View = 'open' | 'mine' | 'closed' | 'all';

interface Props {
    conversations: Paginator<Conversation>;
    counts: { open: number; mine: number; unread: number };
    view: View;
    search: string;
}

export default function Index({ conversations, counts, view, search }: Props) {
    const { path } = useCompany();
    const [query, setQuery] = useState(search);

    usePoll(10_000, { only: ['conversations', 'counts', 'unreadConversations'] });

    const tabs: { value: View; label: string; count?: number }[] = [
        { value: 'open', label: 'Open', count: counts.open },
        { value: 'mine', label: 'Assigned to me', count: counts.mine },
        { value: 'closed', label: 'Closed' },
        { value: 'all', label: 'All' },
    ];

    function filter(params: { view?: View; search?: string }) {
        router.get(path('/conversations'), { view, search: query, ...params }, { preserveState: true, replace: true });
    }

    function submit(event: FormEvent) {
        event.preventDefault();
        filter({ search: query });
    }

    return (
        <AppLayout title="Inbox">
            <Card>
                <div className="space-y-4">
                    <div className="flex flex-wrap items-center justify-between gap-3">
                        <nav className="flex flex-wrap gap-1">
                            {tabs.map((tab) => (
                                <button
                                    key={tab.value}
                                    onClick={() => filter({ view: tab.value })}
                                    className={`rounded-lg px-3 py-1.5 text-sm font-medium ${view === tab.value ? 'bg-emerald-600 text-white' : 'text-slate-600 hover:bg-slate-100'}`}
                                >
                                    {tab.label}
                                    {tab.count !== undefined && (
                                        <span className="ml-1.5 tabular-nums">{tab.count}</span>
                                    )}
                                </button>
                            ))}
                        </nav>
                        <form onSubmit={submit}>
                            <Input
                                type="search"
                                placeholder="Search name or phone"
                                value={query}
                                onChange={(event) => setQuery(event.target.value)}
                                className="w-64"
                            />
                        </form>
                    </div>

                    {conversations.data.length === 0 ? (
                        <EmptyState title="No conversations here">
                            When contacts message your WhatsApp number, their chats show up here. You can also start one
                            from a contact's page.
                        </EmptyState>
                    ) : (
                        <ul className="-mx-5 divide-y divide-slate-100">
                            {conversations.data.map((conversation) => {
                                const contact = conversation.contact;
                                const latest = contact?.latest_message;

                                return (
                                    <li key={conversation.id}>
                                        <Link
                                            href={path(`/conversations/${conversation.id}`)}
                                            className="flex items-start gap-3 px-5 py-3 hover:bg-slate-50"
                                        >
                                            <span className="flex size-9 shrink-0 items-center justify-center rounded-full bg-emerald-100 text-sm font-semibold text-emerald-800">
                                                {contact?.name.charAt(0).toUpperCase()}
                                            </span>
                                            <div className="min-w-0 flex-1">
                                                <div className="flex items-baseline justify-between gap-2">
                                                    <p
                                                        className={`truncate text-sm ${conversation.unread ? 'font-semibold text-slate-900' : 'font-medium text-slate-800'}`}
                                                    >
                                                        {contact?.name}
                                                        <span className="ml-2 font-normal text-slate-400 tabular-nums">
                                                            +{contact?.phone}
                                                        </span>
                                                    </p>
                                                    <span className="shrink-0 text-xs text-slate-500">
                                                        {formatTime(conversation.last_message_at)}
                                                    </span>
                                                </div>
                                                <div className="mt-0.5 flex items-center justify-between gap-2">
                                                    <p
                                                        className={`truncate text-sm ${conversation.unread ? 'text-slate-900' : 'text-slate-500'}`}
                                                    >
                                                        {latest
                                                            ? `${latest.direction === 'outbound' ? 'You: ' : ''}${latest.body}`
                                                            : 'No messages yet'}
                                                    </p>
                                                    {conversation.unread && (
                                                        <span
                                                            className="size-2.5 shrink-0 rounded-full bg-emerald-500"
                                                            aria-label="Unread"
                                                        />
                                                    )}
                                                </div>
                                                <div className="mt-1 flex flex-wrap items-center gap-1">
                                                    {contact?.tags?.map((tag) => (
                                                        <TagPill key={tag.id} tag={tag} />
                                                    ))}
                                                    {conversation.assigned_user && (
                                                        <span className="text-xs text-slate-500">
                                                            Assigned to {conversation.assigned_user.name}
                                                        </span>
                                                    )}
                                                </div>
                                            </div>
                                        </Link>
                                    </li>
                                );
                            })}
                        </ul>
                    )}

                    <Pagination paginator={conversations} />
                </div>
            </Card>
        </AppLayout>
    );
}

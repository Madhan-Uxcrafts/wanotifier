import { Link, router, usePoll } from '@inertiajs/react';
import { type FormEvent, useState } from 'react';

import { whatsAppHandle } from '@/components/contacts';
import { Card, EmptyState, Input, Pagination, Select, TagPill } from '@/components/ui';
import { useCompany } from '@/hooks/useCompany';
import AppLayout from '@/layouts/AppLayout';
import {
    type ContactList,
    type Conversation,
    type Paginator,
    type Tag,
    type Team,
    type User,
    formatTime,
} from '@/types';

type View = 'open' | 'mine' | 'unassigned' | 'closed' | 'all';

interface Filters {
    view: View;
    search: string;
    member: number | null;
    team: number | null;
    list: number | null;
    tag: number | null;
}

interface Props {
    conversations: Paginator<Conversation>;
    counts: { open: number; mine: number; unassigned: number; unread: number };
    users: User[];
    teams: Team[];
    lists: ContactList[];
    tags: Tag[];
    auto_assigns: boolean;
    filters: Filters;
}

export default function Index({ conversations, counts, users, teams, lists, tags, auto_assigns, filters }: Props) {
    const { company, path } = useCompany();
    const [query, setQuery] = useState(filters.search);
    const { view } = filters;

    usePoll(10_000, { only: ['conversations', 'counts', 'unreadConversations'] });

    const tabs: { value: View; label: string; count?: number }[] = [
        { value: 'open', label: 'Open', count: counts.open },
        { value: 'mine', label: 'Assigned to me', count: counts.mine },
        { value: 'unassigned', label: 'Unassigned', count: counts.unassigned },
        { value: 'closed', label: 'Closed' },
        { value: 'all', label: 'All' },
    ];
    const choices: {
        name: 'member' | 'team' | 'list' | 'tag';
        any: string;
        options: { id: number; name: string }[];
    }[] = [
        { name: 'member', any: 'Any person', options: users },
        { name: 'team', any: 'Any team', options: teams },
        { name: 'list', any: 'Any list', options: lists },
        { name: 'tag', any: 'Any tag', options: tags },
    ];
    const isNarrowed = filters.search !== '' || choices.some(({ name }) => filters[name] !== null);

    function filter(changes: Partial<Filters>) {
        const next = { ...filters, search: query, ...changes };
        const chosen = Object.entries(next).filter(([, value]) => value !== null && value !== '');
        router.get(path('/conversations'), Object.fromEntries(chosen), { preserveState: true, replace: true });
    }

    function clear() {
        setQuery('');
        filter({ search: '', member: null, team: null, list: null, tag: null });
    }

    function submit(event: FormEvent) {
        event.preventDefault();
        filter({ search: query });
    }

    return (
        <AppLayout title="Inbox">
            {company.can_manage && auto_assigns && counts.unassigned > 0 && view !== 'unassigned' && (
                <p className="rounded-lg border border-amber-200 bg-amber-50 px-4 py-3 text-sm text-amber-900">
                    {counts.unassigned === 1
                        ? '1 open chat has nobody to answer it.'
                        : `${counts.unassigned} open chats have nobody to answer them.`}{' '}
                    <button onClick={() => filter({ view: 'unassigned' })} className="font-medium underline">
                        Show them
                    </button>
                </p>
            )}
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
                                placeholder="Search chats"
                                aria-label="Search names, numbers and messages"
                                value={query}
                                onChange={(event) => setQuery(event.target.value)}
                                className="w-80"
                            />
                        </form>
                    </div>

                    <div className="flex flex-wrap items-center gap-2">
                        {choices
                            .filter(({ name, options }) => options.length > 0 || filters[name] !== null)
                            .map(({ name, any, options }) => (
                                <Select
                                    key={name}
                                    aria-label={any}
                                    value={filters[name] ?? ''}
                                    onChange={(event) => filter({ [name]: Number(event.target.value) || null })}
                                    className="max-w-44"
                                >
                                    <option value="">{any}</option>
                                    {options.map((option) => (
                                        <option key={option.id} value={option.id}>
                                            {option.name}
                                        </option>
                                    ))}
                                </Select>
                            ))}
                        {isNarrowed && (
                            <button onClick={clear} className="px-2 text-sm text-emerald-700 hover:underline">
                                Clear filters
                            </button>
                        )}
                    </div>

                    {conversations.data.length === 0 ? (
                        <EmptyState title="No conversations here">
                            {isNarrowed
                                ? 'No chat matches these filters.'
                                : "When contacts message your WhatsApp number, their chats show up here. You can also start one from a contact's page."}
                        </EmptyState>
                    ) : (
                        <ul className="-mx-5 divide-y divide-slate-100">
                            {conversations.data.map((conversation) => {
                                const contact = conversation.contact;
                                // A search shows the message it found instead of the last one...
                                const latest = contact?.messages?.[0] ?? contact?.latest_message;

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
                                                            {contact && whatsAppHandle(contact)}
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
                                                    <span className="text-xs text-slate-500">
                                                        {handledBy(conversation)}
                                                    </span>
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

function handledBy({ assigned_user, assigned_team }: Conversation): string {
    if (assigned_user) {
        return `Assigned to ${assigned_user.name}${assigned_team ? ` in ${assigned_team.name}` : ''}`;
    }

    return assigned_team ? `Waiting for someone in ${assigned_team.name}` : 'Unassigned';
}

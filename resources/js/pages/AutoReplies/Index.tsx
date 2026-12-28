import { Link, router } from '@inertiajs/react';

import { Badge, Card, EmptyState, LinkButton } from '@/components/ui';
import { useCompany } from '@/hooks/useCompany';
import AppLayout from '@/layouts/AppLayout';
import type { AutoReply } from '@/types';
import { summarize } from '@/types/messages';

interface Props {
    auto_replies: AutoReply[];
    contact_counts: Record<number, number>;
}

export default function Index({ auto_replies, contact_counts }: Props) {
    const { company, path } = useCompany();
    function destroy(autoReply: AutoReply) {
        if (confirm(`Delete the auto-reply for "${autoReply.keywords.join(', ')}"?`)) {
            router.delete(path(`/auto-replies/${autoReply.id}`), { preserveScroll: true });
        }
    }

    return (
        <AppLayout
            title="Auto-replies"
            actions={company.can_manage && <LinkButton href={path('/auto-replies/create')}>New auto-reply</LinkButton>}
        >
            <Card>
                <p className="mb-4 text-sm text-slate-500">
                    When an incoming message matches any of the keywords, the reply is sent straight away. The first
                    match wins, in the order shown. The words that unsubscribe people, set under Automations, never get
                    an auto-reply.
                </p>
                {auto_replies.length === 0 ? (
                    <EmptyState title="No auto-replies yet">
                        Answer common questions like opening hours or prices automatically.
                    </EmptyState>
                ) : (
                    <div className="overflow-x-auto">
                        <table className="w-full text-left text-sm">
                            <thead className="border-b border-slate-200 text-xs text-slate-500 uppercase">
                                <tr>
                                    <th className="py-2 pr-4 font-medium">When a message</th>
                                    <th className="py-2 pr-4 font-medium">Reply</th>
                                    <th className="py-2 pr-4 font-medium">Runs</th>
                                    <th className="py-2 pr-4 font-medium">Contacts</th>
                                    <th className="py-2 pr-4 font-medium">Status</th>
                                    <th className="py-2" />
                                </tr>
                            </thead>
                            <tbody className="divide-y divide-slate-100">
                                {auto_replies.map((autoReply) => (
                                    <tr key={autoReply.id}>
                                        <td className="max-w-xs py-2.5 pr-4">
                                            <span className="text-slate-500">
                                                {autoReply.match_type === 'exact' ? 'is exactly' : 'contains'}
                                            </span>{' '}
                                            <span className="font-medium">{autoReply.keywords.join(', ')}</span>
                                        </td>
                                        <td className="max-w-md truncate py-2.5 pr-4 text-slate-600">
                                            {autoReply.content
                                                ? summarize(autoReply.content)
                                                : `Template: ${autoReply.message_template?.name ?? 'deleted'}`}
                                        </td>
                                        <td className="py-2.5 pr-4 tabular-nums">{autoReply.runs_count ?? 0}</td>
                                        <td className="py-2.5 pr-4 tabular-nums">
                                            {contact_counts[autoReply.id] ?? 0}
                                        </td>
                                        <td className="py-2.5 pr-4">
                                            <Badge status={autoReply.active ? 'active' : 'paused'} />
                                        </td>
                                        <td className="py-2.5 text-right whitespace-nowrap">
                                            <Link
                                                href={path(`/auto-replies/${autoReply.id}`)}
                                                className="text-emerald-700 hover:underline"
                                            >
                                                Log
                                            </Link>
                                            {company.can_manage && (
                                                <>
                                                    <Link
                                                        href={path(`/auto-replies/${autoReply.id}/edit`)}
                                                        className="ml-4 text-emerald-700 hover:underline"
                                                    >
                                                        Edit
                                                    </Link>
                                                    <button
                                                        onClick={() => destroy(autoReply)}
                                                        className="ml-4 text-rose-600 hover:underline"
                                                    >
                                                        Delete
                                                    </button>
                                                </>
                                            )}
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

import { Link, router } from '@inertiajs/react';

import { Badge, Card, EmptyState, LinkButton } from '@/components/ui';
import { useCompany } from '@/hooks/useCompany';
import AppLayout from '@/layouts/AppLayout';
import type { AutoReply } from '@/types';

export default function Index({ auto_replies }: { auto_replies: AutoReply[] }) {
    const { company, path } = useCompany();
    function destroy(autoReply: AutoReply) {
        if (confirm(`Delete the auto-reply for "${autoReply.keyword}"?`)) {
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
                    When an incoming message matches a keyword, the reply is sent straight away. The first match wins,
                    in the order shown. STOP and UNSUBSCRIBE are handled separately and never get an auto-reply.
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
                                    <th className="py-2 pr-4 font-medium">Status</th>
                                    <th className="py-2" />
                                </tr>
                            </thead>
                            <tbody className="divide-y divide-slate-100">
                                {auto_replies.map((autoReply) => (
                                    <tr key={autoReply.id}>
                                        <td className="py-2.5 pr-4 whitespace-nowrap">
                                            <span className="text-slate-500">
                                                {autoReply.match_type === 'exact' ? 'is exactly' : 'contains'}
                                            </span>{' '}
                                            <span className="font-medium">"{autoReply.keyword}"</span>
                                        </td>
                                        <td className="max-w-md truncate py-2.5 pr-4 text-slate-600">
                                            {autoReply.reply}
                                        </td>
                                        <td className="py-2.5 pr-4">
                                            <Badge status={autoReply.active ? 'active' : 'paused'} />
                                        </td>
                                        <td className="py-2.5 text-right whitespace-nowrap">
                                            {company.can_manage && (
                                                <>
                                                    {' '}
                                                    <Link
                                                        href={path(`/auto-replies/${autoReply.id}/edit`)}
                                                        className="text-emerald-700 hover:underline"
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
                                            )}{' '}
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

import { whatsAppHandle } from '@/components/contacts';
import { Badge, Card, EmptyState, LinkButton, Pagination } from '@/components/ui';
import { useCompany } from '@/hooks/useCompany';
import AppLayout from '@/layouts/AppLayout';
import { type AutoReply, type AutoReplyRun, type Paginator, formatDate } from '@/types';

interface Props {
    auto_reply: AutoReply;
    runs: Paginator<AutoReplyRun>;
    contacts: number;
}

export default function Show({ auto_reply, runs, contacts }: Props) {
    const { company, path } = useCompany();

    return (
        <AppLayout
            title={auto_reply.keywords.join(', ')}
            actions={
                <>
                    <Badge status={auto_reply.active ? 'active' : 'paused'} />
                    {company.can_manage && (
                        <LinkButton href={path(`/auto-replies/${auto_reply.id}/edit`)} variant="secondary">
                            Edit
                        </LinkButton>
                    )}
                </>
            }
        >
            <div className="grid gap-4 sm:grid-cols-2">
                <Figure label="Times it ran" value={runs.total} />
                <Figure label="Different contacts" value={contacts} />
            </div>

            <Card title="Log">
                {runs.data.length === 0 ? (
                    <EmptyState title="It hasn't run yet">Each answer it sends is listed here.</EmptyState>
                ) : (
                    <div className="space-y-4">
                        <table className="w-full text-left text-sm">
                            <thead className="border-b border-slate-200 text-xs text-slate-500 uppercase">
                                <tr>
                                    <th className="py-2 pr-4 font-medium">Contact</th>
                                    <th className="py-2 pr-4 font-medium">Result</th>
                                    <th className="py-2 font-medium">When</th>
                                </tr>
                            </thead>
                            <tbody className="divide-y divide-slate-100">
                                {runs.data.map((run) => (
                                    <tr key={run.id}>
                                        <td className="py-2.5 pr-4">
                                            <p className="font-medium">{run.contact?.name ?? 'Deleted contact'}</p>
                                            {run.contact && (
                                                <p className="text-xs text-slate-500">{whatsAppHandle(run.contact)}</p>
                                            )}
                                        </td>
                                        <td className="py-2.5 pr-4">
                                            {run.error ? (
                                                <span className="text-rose-600">Not answered. {run.error}</span>
                                            ) : (
                                                'Answered'
                                            )}
                                        </td>
                                        <td className="py-2.5 text-slate-500">{formatDate(run.created_at)}</td>
                                    </tr>
                                ))}
                            </tbody>
                        </table>
                        <Pagination paginator={runs} />
                    </div>
                )}
            </Card>
        </AppLayout>
    );
}

function Figure({ label, value }: { label: string; value: number }) {
    return (
        <div className="rounded-xl border border-slate-200 bg-white p-4 shadow-xs">
            <p className="text-xs text-slate-500">{label}</p>
            <p className="mt-1 text-xl font-semibold tabular-nums">{value.toLocaleString()}</p>
        </div>
    );
}

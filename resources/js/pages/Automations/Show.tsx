import { whatsAppHandle } from '@/components/contacts';
import { Badge, Card, EmptyState, LinkButton, Pagination } from '@/components/ui';
import { useCompany } from '@/hooks/useCompany';
import AppLayout from '@/layouts/AppLayout';
import { type Paginator, formatDate } from '@/types';
import { type Automation, type AutomationRun, automationText } from '@/types/automations';

interface Props {
    automation: Automation;
    runs: Paginator<AutomationRun>;
    contacts: number;
}

export default function Show({ automation, runs, contacts }: Props) {
    const { company, path } = useCompany();

    return (
        <AppLayout
            title={automationText[automation.kind].name}
            actions={
                <>
                    <Badge status={automation.active_since ? 'active' : 'paused'} />
                    <LinkButton href={path('/automations')} variant="secondary">
                        All automations
                    </LinkButton>
                    {company.can_manage && (
                        <LinkButton href={path(`/automations/${automation.id}/edit`)} variant="secondary">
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
                    <EmptyState title="It hasn’t run yet">Everyone it runs for is listed here.</EmptyState>
                ) : (
                    <div className="space-y-4">
                        <div className="overflow-x-auto">
                            <table className="w-full text-left text-sm">
                                <thead className="border-b border-slate-200 text-xs text-slate-500 uppercase">
                                    <tr>
                                        <th className="py-2 pr-4 font-medium">Contact</th>
                                        <th className="py-2 pr-4 font-medium">Message</th>
                                        <th className="py-2 font-medium">When</th>
                                    </tr>
                                </thead>
                                <tbody className="divide-y divide-slate-100">
                                    {runs.data.map((run) => (
                                        <tr key={run.id}>
                                            <td className="py-2.5 pr-4">
                                                <p className="font-medium">{run.contact?.name}</p>
                                                <p className="text-xs text-slate-500">
                                                    {run.contact && whatsAppHandle(run.contact)}
                                                </p>
                                            </td>
                                            <td className="max-w-md py-2.5 pr-4">
                                                {run.message ? (
                                                    <>
                                                        <p className="truncate text-slate-600">{run.message.body}</p>
                                                        <Badge status={run.message.status} />
                                                        {run.message.error && (
                                                            <p className="mt-1 text-xs text-rose-600">
                                                                {run.message.error}
                                                            </p>
                                                        )}
                                                    </>
                                                ) : (
                                                    <span className="text-slate-500">No confirmation sent</span>
                                                )}
                                            </td>
                                            <td className="py-2.5 whitespace-nowrap text-slate-500">
                                                {formatDate(run.created_at)}
                                            </td>
                                        </tr>
                                    ))}
                                </tbody>
                            </table>
                        </div>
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

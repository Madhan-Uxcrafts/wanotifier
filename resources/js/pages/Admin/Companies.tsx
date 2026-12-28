import { router, useForm } from '@inertiajs/react';
import { type FormEvent, useState } from 'react';

import { Button, Card, Dialog, EmptyState, Field, Input, Pagination } from '@/components/ui';
import AdminLayout from '@/layouts/AdminLayout';
import { formatDay, type Paginator } from '@/types';

interface AdminCompany {
    id: number;
    name: string;
    slug: string;
    status: 'active' | 'suspended';
    owners: { name: string; email: string }[];
    team_size: number;
    whatsapp_connected: boolean;
    sent_last_30_days: number;
    templates_today: number;
    daily_template_limit: number;
    created_at: string;
}

export default function Companies({ results, search }: { results: Paginator<AdminCompany>; search: string }) {
    const [query, setQuery] = useState(search);
    const [limiting, setLimiting] = useState<AdminCompany | null>(null);

    function submit(event: FormEvent) {
        event.preventDefault();
        router.get('/admin', query.trim() ? { search: query.trim() } : {}, { preserveState: true });
    }

    function suspend(company: AdminCompany) {
        const warning = `Suspend ${company.name}? Its team is locked out, and messages still waiting to be sent will fail for good.`;
        if (confirm(warning)) {
            router.post(`/admin/companies/${company.slug}/suspension`, {}, { preserveScroll: true });
        }
    }

    function reactivate(company: AdminCompany) {
        router.delete(`/admin/companies/${company.slug}/suspension`, { preserveScroll: true });
    }

    return (
        <AdminLayout title="Companies">
            <form onSubmit={submit} className="flex max-w-md gap-2">
                <Input
                    type="search"
                    aria-label="Search companies"
                    placeholder="Name or address"
                    value={query}
                    onChange={(event) => setQuery(event.target.value)}
                />
                <Button variant="secondary">Search</Button>
            </form>

            <Card title={`${results.total} ${results.total === 1 ? 'company' : 'companies'}`}>
                {results.data.length === 0 ? (
                    <EmptyState title="No companies found" />
                ) : (
                    <div className="overflow-x-auto">
                        <table className="w-full text-left text-sm">
                            <thead className="border-b border-slate-200 text-xs text-slate-500 uppercase">
                                <tr>
                                    <th className="py-2 pr-4 font-medium">Company</th>
                                    <th className="py-2 pr-4 font-medium">Owner</th>
                                    <th className="py-2 pr-4 text-right font-medium">Team</th>
                                    <th className="py-2 pr-4 font-medium">WhatsApp</th>
                                    <th className="py-2 pr-4 text-right font-medium">Sent, 30 days</th>
                                    <th className="py-2 pr-4 text-right font-medium">Templates, 24 hours</th>
                                    <th className="py-2 font-medium">
                                        <span className="sr-only">Actions</span>
                                    </th>
                                </tr>
                            </thead>
                            <tbody className="divide-y divide-slate-100">
                                {results.data.map((company) => (
                                    <tr key={company.id}>
                                        <td className="py-3 pr-4">
                                            <p className="font-medium">
                                                {company.name}
                                                {company.status === 'suspended' && (
                                                    <span className="ml-2 rounded-md bg-rose-100 px-1.5 py-0.5 text-xs text-rose-800">
                                                        Suspended
                                                    </span>
                                                )}
                                            </p>
                                            <p className="text-xs text-slate-500">
                                                /{company.slug} · since {formatDay(company.created_at)}
                                            </p>
                                        </td>
                                        <td className="py-3 pr-4">
                                            {company.owners.length === 0 && '—'}
                                            {company.owners.map((owner) => (
                                                <div key={owner.email}>
                                                    <p>{owner.name}</p>
                                                    <p className="text-xs text-slate-500">{owner.email}</p>
                                                </div>
                                            ))}
                                        </td>
                                        <td className="py-3 pr-4 text-right tabular-nums">{company.team_size}</td>
                                        <td className="py-3 pr-4">
                                            {company.whatsapp_connected ? 'Connected' : 'Not connected'}
                                        </td>
                                        <td className="py-3 pr-4 text-right tabular-nums">
                                            {company.sent_last_30_days.toLocaleString()}
                                        </td>
                                        <td className="py-3 pr-4 text-right whitespace-nowrap tabular-nums">
                                            {company.templates_today.toLocaleString()} of{' '}
                                            {company.daily_template_limit.toLocaleString()}
                                        </td>
                                        <td className="py-3 text-right whitespace-nowrap">
                                            <button
                                                onClick={() => setLimiting(company)}
                                                className="mr-4 text-slate-600 hover:underline"
                                            >
                                                Change limit
                                            </button>
                                            {company.status === 'suspended' ? (
                                                <button
                                                    onClick={() => reactivate(company)}
                                                    className="text-emerald-700 hover:underline"
                                                >
                                                    Reactivate
                                                </button>
                                            ) : (
                                                <button
                                                    onClick={() => suspend(company)}
                                                    className="text-rose-600 hover:underline"
                                                >
                                                    Suspend
                                                </button>
                                            )}
                                        </td>
                                    </tr>
                                ))}
                            </tbody>
                        </table>
                    </div>
                )}
            </Card>
            <Pagination paginator={results} />

            {limiting && <LimitDialog company={limiting} onClose={() => setLimiting(null)} />}
        </AdminLayout>
    );
}

function LimitDialog({ company, onClose }: { company: AdminCompany; onClose: () => void }) {
    const { data, setData, put, processing, errors } = useForm({
        daily_template_limit: String(company.daily_template_limit),
    });

    function submit(event: FormEvent) {
        event.preventDefault();
        put(`/admin/companies/${company.slug}/limit`, { preserveScroll: true, onSuccess: onClose });
    }

    return (
        <Dialog title={`Limit of ${company.name}`} onClose={onClose}>
            <form onSubmit={submit} className="space-y-5">
                <Field
                    label="Template messages in any 24 hours"
                    error={errors.daily_template_limit}
                    hint="WhatsApp has its own limit for each number, so don't set more than that."
                >
                    <Input
                        type="number"
                        min={0}
                        value={data.daily_template_limit}
                        onChange={(event) => setData('daily_template_limit', event.target.value)}
                    />
                </Field>
                <Button disabled={processing}>Save limit</Button>
            </form>
        </Dialog>
    );
}

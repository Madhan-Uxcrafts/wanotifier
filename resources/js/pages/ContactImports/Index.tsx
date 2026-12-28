import { useForm, usePoll } from '@inertiajs/react';
import { type FormEvent, useEffect, useState } from 'react';

import { RecordPicker } from '@/components/contacts';
import { ImportSteps } from '@/components/ImportSteps';
import { Badge, Button, Card, EmptyState, Field, Input, Pagination, Select } from '@/components/ui';
import { useCompany } from '@/hooks/useCompany';
import AppLayout from '@/layouts/AppLayout';
import { type ContactImport, type ContactList, type Paginator, type Tag, formatDate } from '@/types';

interface Props {
    imports: Paginator<ContactImport>;
    total: number;
    lists: ContactList[];
    tags: Tag[];
}

export default function Index({ imports, total, lists, tags }: Props) {
    const running = imports.data.some((item) => item.status === 'queued' || item.status === 'processing');
    const { start, stop } = usePoll(2000, { only: ['imports', 'total', 'lists'] }, { autoStart: false });

    useEffect(() => {
        if (running) {
            start();
        } else {
            stop();
        }
    }, [running]);

    return (
        <AppLayout title="Import / Export">
            <div className="grid gap-6 lg:grid-cols-3">
                <div className="space-y-6 lg:col-span-2">
                    <Card title="Import contacts from a CSV file">
                        <UploadForm lists={lists} tags={tags} />
                    </Card>
                    <Card title="Import history">
                        <History imports={imports} />
                    </Card>
                </div>
                <div>
                    <Card title="Export contacts">
                        <ExportForm lists={lists} total={total} />
                    </Card>
                </div>
            </div>
        </AppLayout>
    );
}

function UploadForm({ lists, tags }: { lists: ContactList[]; tags: Tag[] }) {
    const { path } = useCompany();
    const { data, setData, post, processing, progress, errors } = useForm({
        file: null as File | null,
        contact_list_id: null as number | null,
        tag_ids: [] as number[],
        subscribed: true,
    });

    function submit(event: FormEvent) {
        event.preventDefault();
        post(path('/contact-imports'), { forceFormData: true });
    }

    return (
        <form onSubmit={submit} className="space-y-5">
            <ImportSteps current={1} />
            <RecordPicker
                kind="list"
                label="Contact list"
                multiple={false}
                records={lists}
                selected={data.contact_list_id ? [data.contact_list_id] : []}
                error={errors.contact_list_id}
                onChange={(ids) => setData('contact_list_id', ids[0] ?? null)}
            />
            <Field
                label="Contacts file"
                error={errors.file}
                hint="CSV with column names in the first row and country codes in the numbers. Up to 16 MB."
            >
                <Input
                    type="file"
                    accept=".csv,.txt"
                    onChange={(event) => setData('file', event.target.files?.[0] ?? null)}
                />
            </Field>
            <RecordPicker
                kind="tag"
                label="Contact tags (optional)"
                records={tags}
                selected={data.tag_ids}
                error={errors.tag_ids}
                onChange={(ids) => setData('tag_ids', ids)}
            />
            <Field label="Contact status" hint="Applies to new contacts. Existing contacts keep their status.">
                <Select
                    value={data.subscribed ? 'subscribed' : 'unsubscribed'}
                    onChange={(event) => setData('subscribed', event.target.value === 'subscribed')}
                >
                    <option value="subscribed">Subscribed</option>
                    <option value="unsubscribed">Unsubscribed</option>
                </Select>
            </Field>
            <div className="flex justify-end">
                <Button type="submit" disabled={processing || !data.file || !data.contact_list_id}>
                    {progress ? `Uploading ${progress.percentage ?? 0}%` : 'Continue'}
                </Button>
            </div>
        </form>
    );
}

function History({ imports }: { imports: Paginator<ContactImport> }) {
    if (imports.data.length === 0) {
        return <EmptyState title="No imports yet" />;
    }

    return (
        <div className="space-y-4">
            <div className="overflow-x-auto">
                <table className="w-full text-left text-sm">
                    <thead className="border-b border-slate-200 text-xs text-slate-500 uppercase">
                        <tr>
                            {['ID', 'Status', 'Progress', 'Processed', 'Total', 'Started', 'Finished'].map((label) => (
                                <th key={label} className="py-2 pr-4 font-medium">
                                    {label}
                                </th>
                            ))}
                        </tr>
                    </thead>
                    <tbody className="divide-y divide-slate-100">
                        {imports.data.map((item) => (
                            <tr key={item.id}>
                                <td className="py-2.5 pr-4">{item.id}</td>
                                <td className="py-2.5 pr-4">
                                    {item.status !== 'draft' && <Badge status={item.status} />}
                                </td>
                                <td className="py-2.5 pr-4">
                                    <progress max={item.total} value={item.processed} className="w-24" />
                                </td>
                                <td className="py-2.5 pr-4 whitespace-nowrap">
                                    {item.processed.toLocaleString()}
                                    {item.skipped > 0 && (
                                        <span className="block text-xs text-amber-700">
                                            {item.skipped.toLocaleString()} without a valid number
                                        </span>
                                    )}
                                </td>
                                <td className="py-2.5 pr-4">{item.total.toLocaleString()}</td>
                                <td className="py-2.5 pr-4">{formatDate(item.started_at)}</td>
                                <td className="py-2.5 pr-4">{formatDate(item.finished_at)}</td>
                            </tr>
                        ))}
                    </tbody>
                </table>
            </div>
            <Pagination paginator={imports} />
        </div>
    );
}

function ExportForm({ lists, total }: { lists: ContactList[]; total: number }) {
    const { path } = useCompany();
    const [list, setList] = useState('');

    return (
        <div className="space-y-4">
            <Field label="Contact list to export">
                <Select value={list} onChange={(event) => setList(event.target.value)}>
                    <option value="">All contacts ({total.toLocaleString()})</option>
                    {lists.map((item) => (
                        <option key={item.id} value={item.id}>
                            {item.name} ({(item.contacts_count ?? 0).toLocaleString()})
                        </option>
                    ))}
                </Select>
            </Field>
            <a
                href={path(list ? `/contacts/export?list=${list}` : '/contacts/export')}
                download
                className="inline-flex rounded-lg bg-emerald-600 px-4 py-2 text-sm font-medium text-white hover:bg-emerald-700"
            >
                Export CSV
            </a>
        </div>
    );
}

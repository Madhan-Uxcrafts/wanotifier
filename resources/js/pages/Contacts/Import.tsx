import { useForm } from '@inertiajs/react';
import type { FormEvent } from 'react';

import { Button, Card, Field, Input, Select } from '@/components/ui';
import { useCompany } from '@/hooks/useCompany';
import AppLayout from '@/layouts/AppLayout';
import type { ContactList } from '@/types';

export default function Import({ lists }: { lists: ContactList[] }) {
    const { path } = useCompany();
    const { data, setData, post, processing, errors } = useForm<{ file: File | null; contact_list_id: string }>({
        file: null,
        contact_list_id: '',
    });

    function submit(event: FormEvent) {
        event.preventDefault();
        post(path('/contacts/import'), { forceFormData: true });
    }

    return (
        <AppLayout title="Import contacts">
            <form onSubmit={submit} className="max-w-2xl">
                <Card>
                    <div className="space-y-5">
                        <div className="rounded-lg bg-slate-50 p-4 text-sm text-slate-600">
                            <p>
                                Upload a CSV file with one contact per line: <code>name,phone,email</code>. The email
                                column is optional, and a header row is skipped automatically.
                            </p>
                            <pre className="mt-2 font-mono text-xs text-slate-500">
                                name,phone,email{'\n'}Asha Rao,+91 98765 43210,asha@example.com
                            </pre>
                            <p className="mt-2">
                                Numbers that already exist update the contact's name instead of creating a duplicate.
                            </p>
                        </div>

                        <Field label="CSV file" error={errors.file}>
                            <Input
                                type="file"
                                accept=".csv,.txt"
                                onChange={(event) => setData('file', event.target.files?.[0] ?? null)}
                            />
                        </Field>

                        <Field label="Add to list (optional)" error={errors.contact_list_id}>
                            <Select
                                value={data.contact_list_id}
                                onChange={(event) => setData('contact_list_id', event.target.value)}
                            >
                                <option value="">Don't add to a list</option>
                                {lists.map((list) => (
                                    <option key={list.id} value={list.id}>
                                        {list.name}
                                    </option>
                                ))}
                            </Select>
                        </Field>

                        <Button type="submit" disabled={processing || !data.file}>
                            Import
                        </Button>
                    </div>
                </Card>
            </form>
        </AppLayout>
    );
}

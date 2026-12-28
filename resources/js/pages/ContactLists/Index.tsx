import { Link, router, useForm } from '@inertiajs/react';
import type { FormEvent } from 'react';

import { Button, Card, EmptyState, Field, Input } from '@/components/ui';
import { useCompany } from '@/hooks/useCompany';
import AppLayout from '@/layouts/AppLayout';
import type { ContactList } from '@/types';

export default function Index({ lists }: { lists: ContactList[] }) {
    const { company, path } = useCompany();
    const { data, setData, post, processing, errors, reset } = useForm({ name: '' });

    function submit(event: FormEvent) {
        event.preventDefault();
        post(path('/contact-lists'), { onSuccess: () => reset() });
    }

    function rename(list: ContactList) {
        const name = prompt('New name for this list', list.name);
        if (name && name !== list.name) {
            router.put(path(`/contact-lists/${list.id}`), { name }, { preserveScroll: true });
        }
    }

    function destroy(list: ContactList) {
        if (confirm(`Delete the list "${list.name}"? Its contacts are kept.`)) {
            router.delete(path(`/contact-lists/${list.id}`), { preserveScroll: true });
        }
    }

    return (
        <AppLayout title="Contact lists">
            <div className="grid gap-6 lg:grid-cols-3">
                <div className="lg:col-span-2">
                    <Card>
                        {lists.length === 0 ? (
                            <EmptyState title="No lists yet">
                                Lists group contacts so you can send a broadcast to all of them at once.
                            </EmptyState>
                        ) : (
                            <ul className="divide-y divide-slate-100">
                                {lists.map((list) => (
                                    <li key={list.id} className="flex items-center justify-between gap-4 py-3">
                                        <div>
                                            <Link
                                                href={path(`/contacts?list=${list.id}`)}
                                                className="font-medium hover:underline"
                                            >
                                                {list.name}
                                            </Link>
                                            <p className="text-xs text-slate-500">
                                                {list.contacts_count ?? 0} contacts
                                            </p>
                                        </div>
                                        {company.can_manage && (
                                            <div className="text-sm whitespace-nowrap">
                                                <button
                                                    onClick={() => rename(list)}
                                                    className="text-emerald-700 hover:underline"
                                                >
                                                    Rename
                                                </button>
                                                <button
                                                    onClick={() => destroy(list)}
                                                    className="ml-4 text-rose-600 hover:underline"
                                                >
                                                    Delete
                                                </button>
                                            </div>
                                        )}
                                    </li>
                                ))}
                            </ul>
                        )}
                        {errors.name && lists.length > 0 && <p className="mt-2 text-xs text-rose-600">{errors.name}</p>}
                    </Card>
                </div>

                {company.can_manage && (
                    <Card title="New list">
                        <form onSubmit={submit} className="space-y-4">
                            <Field label="Name" error={errors.name}>
                                <Input value={data.name} onChange={(event) => setData('name', event.target.value)} />
                            </Field>
                            <Button type="submit" disabled={processing}>
                                Create list
                            </Button>
                        </form>
                    </Card>
                )}
            </div>
        </AppLayout>
    );
}

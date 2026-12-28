import { Link, router, useForm } from '@inertiajs/react';
import { type FormEvent, useState } from 'react';

import { LocalTable } from '@/components/LocalTable';
import { Button, Dialog, EmptyState, Field, Input } from '@/components/ui';
import { useCompany } from '@/hooks/useCompany';
import AppLayout from '@/layouts/AppLayout';
import type { ContactList } from '@/types';

export default function Index({ lists }: { lists: ContactList[] }) {
    const { company, path } = useCompany();
    const [editing, setEditing] = useState<ContactList | 'new' | null>(null);

    function destroy(list: ContactList) {
        if (confirm(`Delete the list "${list.name}"? Its contacts are kept.`)) {
            router.delete(path(`/contact-lists/${list.id}`), { preserveScroll: true });
        }
    }

    return (
        <AppLayout
            title="Contact lists"
            actions={company.can_manage && <Button onClick={() => setEditing('new')}>Add new</Button>}
        >
            <LocalTable
                rows={lists}
                searchBy={(list) => list.name}
                empty={
                    <EmptyState title="No lists yet">
                        Lists group contacts so you can send a broadcast to all of them at once.
                    </EmptyState>
                }
                columns={[
                    {
                        label: 'List name',
                        sortBy: (list) => list.name,
                        render: (list) => (
                            <span className="flex items-center gap-2">
                                <Link
                                    href={path(`/contacts?list=${list.id}`)}
                                    className="font-medium text-emerald-700 hover:underline"
                                >
                                    {list.name}
                                </Link>
                                {list.is_default && (
                                    <span className="rounded bg-slate-200 px-1.5 py-0.5 text-xs text-slate-700">
                                        Default list
                                    </span>
                                )}
                            </span>
                        ),
                    },
                    { label: 'ID', sortBy: (list) => list.id, render: (list) => list.id },
                    {
                        label: 'Total contacts',
                        sortBy: (list) => list.contacts_count ?? 0,
                        render: (list) => (list.contacts_count ?? 0).toLocaleString(),
                    },
                ]}
                actions={(list) =>
                    company.can_manage && (
                        <span className="space-x-4">
                            <button onClick={() => setEditing(list)} className="text-emerald-700 hover:underline">
                                Edit
                            </button>
                            {!list.is_default && (
                                <button onClick={() => destroy(list)} className="text-rose-600 hover:underline">
                                    Delete
                                </button>
                            )}
                        </span>
                    )
                }
            />
            {editing && <ListDialog list={editing === 'new' ? null : editing} onClose={() => setEditing(null)} />}
        </AppLayout>
    );
}

function ListDialog({ list, onClose }: { list: ContactList | null; onClose: () => void }) {
    const { path } = useCompany();
    const { data, setData, post, put, processing, errors } = useForm({ name: list?.name ?? '' });

    function submit(event: FormEvent) {
        event.preventDefault();
        const options = { preserveScroll: true, onSuccess: onClose };

        if (list) {
            put(path(`/contact-lists/${list.id}`), options);
        } else {
            post(path('/contact-lists'), options);
        }
    }

    return (
        <Dialog title={list ? 'Edit list' : 'Add new list'} onClose={onClose}>
            <form onSubmit={submit} className="space-y-5">
                <Field label="List name" error={errors.name}>
                    <Input autoFocus value={data.name} onChange={(event) => setData('name', event.target.value)} />
                </Field>
                <div className="flex justify-end gap-2">
                    <Button type="button" variant="secondary" onClick={onClose}>
                        Close
                    </Button>
                    <Button type="submit" disabled={processing}>
                        Save changes
                    </Button>
                </div>
            </form>
        </Dialog>
    );
}

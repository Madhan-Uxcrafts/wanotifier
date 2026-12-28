import { Link, router, useForm } from '@inertiajs/react';
import { type FormEvent, useState } from 'react';

import { LocalTable } from '@/components/LocalTable';
import { Button, Dialog, EmptyState, Field, Input, Select, TagPill } from '@/components/ui';
import { useCompany } from '@/hooks/useCompany';
import AppLayout from '@/layouts/AppLayout';
import type { Tag, TagColor } from '@/types';

export default function Index({ tags, colors }: { tags: Tag[]; colors: TagColor[] }) {
    const { company, path } = useCompany();
    const [editing, setEditing] = useState<Tag | 'new' | null>(null);

    function destroy(tag: Tag) {
        if (confirm(`Delete the tag "${tag.name}"? Contacts keep everything else.`)) {
            router.delete(path(`/tags/${tag.id}`), { preserveScroll: true });
        }
    }

    return (
        <AppLayout
            title="Contact tags"
            actions={company.can_manage && <Button onClick={() => setEditing('new')}>Add new</Button>}
        >
            <LocalTable
                rows={tags}
                searchBy={(tag) => tag.name}
                empty={
                    <EmptyState title="No tags yet">
                        Tags label contacts, such as "VIP" or "Follow up", so the team can spot them in the inbox and
                        filter contacts.
                    </EmptyState>
                }
                columns={[
                    {
                        label: 'Tag name',
                        sortBy: (tag) => tag.name,
                        render: (tag) => (
                            <Link href={path(`/contacts?tags[]=${tag.id}`)}>
                                <TagPill tag={tag} />
                            </Link>
                        ),
                    },
                    { label: 'ID', sortBy: (tag) => tag.id, render: (tag) => tag.id },
                    {
                        label: 'Total contacts',
                        sortBy: (tag) => tag.contacts_count ?? 0,
                        render: (tag) => (tag.contacts_count ?? 0).toLocaleString(),
                    },
                ]}
                actions={(tag) =>
                    company.can_manage && (
                        <span className="space-x-4">
                            <button onClick={() => setEditing(tag)} className="text-emerald-700 hover:underline">
                                Edit
                            </button>
                            <button onClick={() => destroy(tag)} className="text-rose-600 hover:underline">
                                Delete
                            </button>
                        </span>
                    )
                }
            />
            {editing && (
                <TagDialog tag={editing === 'new' ? null : editing} colors={colors} onClose={() => setEditing(null)} />
            )}
        </AppLayout>
    );
}

function TagDialog({ tag, colors, onClose }: { tag: Tag | null; colors: TagColor[]; onClose: () => void }) {
    const { path } = useCompany();
    const { data, setData, post, put, processing, errors } = useForm({
        name: tag?.name ?? '',
        color: tag?.color ?? ('sky' as TagColor),
    });

    function submit(event: FormEvent) {
        event.preventDefault();
        const options = { preserveScroll: true, onSuccess: onClose };

        if (tag) {
            put(path(`/tags/${tag.id}`), options);
        } else {
            post(path('/tags'), options);
        }
    }

    return (
        <Dialog title={tag ? 'Edit tag' : 'Add new tag'} onClose={onClose}>
            <form onSubmit={submit} className="space-y-5">
                <Field label="Tag name" error={errors.name}>
                    <Input autoFocus value={data.name} onChange={(event) => setData('name', event.target.value)} />
                </Field>
                <Field label="Color" error={errors.color}>
                    <Select
                        value={data.color}
                        onChange={(event) => setData('color', event.target.value as TagColor)}
                        className="capitalize"
                    >
                        {colors.map((color) => (
                            <option key={color} value={color}>
                                {color}
                            </option>
                        ))}
                    </Select>
                </Field>
                {data.name && <TagPill tag={data} />}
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

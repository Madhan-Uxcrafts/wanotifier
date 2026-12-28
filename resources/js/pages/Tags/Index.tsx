import { Link, router, useForm } from '@inertiajs/react';
import type { FormEvent } from 'react';

import { Button, Card, EmptyState, Field, Input, Select, TagPill } from '@/components/ui';
import { useCompany } from '@/hooks/useCompany';
import AppLayout from '@/layouts/AppLayout';
import type { Tag, TagColor } from '@/types';

export default function Index({ tags, colors }: { tags: Tag[]; colors: TagColor[] }) {
    const { company, path } = useCompany();
    const { data, setData, post, processing, errors, reset } = useForm({ name: '', color: 'sky' as TagColor });

    function submit(event: FormEvent) {
        event.preventDefault();
        post(path('/tags'), { onSuccess: () => reset() });
    }

    function rename(tag: Tag) {
        const name = prompt('New name for this tag', tag.name);
        if (name && name !== tag.name) {
            router.put(path(`/tags/${tag.id}`), { name, color: tag.color }, { preserveScroll: true });
        }
    }

    function recolor(tag: Tag, color: string) {
        router.put(path(`/tags/${tag.id}`), { name: tag.name, color }, { preserveScroll: true });
    }

    function destroy(tag: Tag) {
        if (confirm(`Delete the tag "${tag.name}"? Contacts keep everything else.`)) {
            router.delete(path(`/tags/${tag.id}`), { preserveScroll: true });
        }
    }

    return (
        <AppLayout title="Tags">
            <div className="grid gap-6 lg:grid-cols-3">
                <div className="lg:col-span-2">
                    <Card>
                        {tags.length === 0 ? (
                            <EmptyState title="No tags yet">
                                Tags label contacts, such as "VIP" or "Follow up", so the team can spot them in the
                                inbox and filter contacts.
                            </EmptyState>
                        ) : (
                            <ul className="divide-y divide-slate-100">
                                {tags.map((tag) => (
                                    <li key={tag.id} className="flex items-center justify-between gap-4 py-3">
                                        <div className="flex items-center gap-3">
                                            <TagPill tag={tag} />
                                            <Link
                                                href={path(`/contacts?tag=${tag.id}`)}
                                                className="text-xs text-slate-500 hover:underline"
                                            >
                                                {tag.contacts_count ?? 0} contacts
                                            </Link>
                                        </div>
                                        {company.can_manage && (
                                            <div className="flex items-center gap-4 text-sm whitespace-nowrap">
                                                <select
                                                    aria-label={`Color for ${tag.name}`}
                                                    value={tag.color}
                                                    onChange={(event) => recolor(tag, event.target.value)}
                                                    className="rounded-md border border-slate-200 px-2 py-1 text-xs capitalize"
                                                >
                                                    {colors.map((color) => (
                                                        <option key={color} value={color}>
                                                            {color}
                                                        </option>
                                                    ))}
                                                </select>
                                                <button
                                                    onClick={() => rename(tag)}
                                                    className="text-emerald-700 hover:underline"
                                                >
                                                    Rename
                                                </button>
                                                <button
                                                    onClick={() => destroy(tag)}
                                                    className="text-rose-600 hover:underline"
                                                >
                                                    Delete
                                                </button>
                                            </div>
                                        )}
                                    </li>
                                ))}
                            </ul>
                        )}
                        {errors.name && tags.length > 0 && <p className="mt-2 text-xs text-rose-600">{errors.name}</p>}
                    </Card>
                </div>

                {company.can_manage && (
                    <Card title="New tag">
                        <form onSubmit={submit} className="space-y-4">
                            <Field label="Name" error={errors.name}>
                                <Input value={data.name} onChange={(event) => setData('name', event.target.value)} />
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
                            <div>
                                <Button type="submit" disabled={processing}>
                                    Create tag
                                </Button>
                            </div>
                        </form>
                    </Card>
                )}
            </div>
        </AppLayout>
    );
}

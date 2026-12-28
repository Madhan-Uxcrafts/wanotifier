import { useForm } from '@inertiajs/react';
import type { FormEvent } from 'react';

import { Button, Card, Field, Input, LinkButton, TagPill } from '@/components/ui';
import { useCompany } from '@/hooks/useCompany';
import AppLayout from '@/layouts/AppLayout';
import type { Contact, ContactList, Tag } from '@/types';

interface Props {
    contact: Contact | null;
    list_ids: number[];
    tag_ids: number[];
    lists: ContactList[];
    tags: Tag[];
}

export default function Form({ contact, list_ids, tag_ids, lists, tags }: Props) {
    const { path } = useCompany();
    const { data, setData, post, put, processing, errors } = useForm({
        name: contact?.name ?? '',
        phone: contact ? `+${contact.phone}` : '',
        email: contact?.email ?? '',
        subscribed: contact?.subscribed ?? true,
        list_ids,
        tag_ids,
    });

    function submit(event: FormEvent) {
        event.preventDefault();
        if (contact) {
            put(path(`/contacts/${contact.id}`));
        } else {
            post(path('/contacts'));
        }
    }

    function toggleList(id: number) {
        setData(
            'list_ids',
            data.list_ids.includes(id) ? data.list_ids.filter((item) => item !== id) : [...data.list_ids, id],
        );
    }

    function toggleTag(id: number) {
        setData(
            'tag_ids',
            data.tag_ids.includes(id) ? data.tag_ids.filter((item) => item !== id) : [...data.tag_ids, id],
        );
    }

    return (
        <AppLayout title={contact ? `Edit ${contact.name}` : 'Add contact'}>
            <form onSubmit={submit} className="max-w-2xl">
                <Card>
                    <div className="space-y-5">
                        <Field label="Name" error={errors.name}>
                            <Input value={data.name} onChange={(event) => setData('name', event.target.value)} />
                        </Field>
                        <Field
                            label="WhatsApp number"
                            error={errors.phone}
                            hint="Include the country code, for example +91 98765 43210."
                        >
                            <Input
                                type="tel"
                                value={data.phone}
                                onChange={(event) => setData('phone', event.target.value)}
                            />
                        </Field>
                        <Field label="Email (optional)" error={errors.email}>
                            <Input
                                type="email"
                                value={data.email}
                                onChange={(event) => setData('email', event.target.value)}
                            />
                        </Field>

                        <fieldset className="space-y-2">
                            <legend className="text-sm font-medium text-slate-700">Lists</legend>
                            {lists.length === 0 && (
                                <p className="text-sm text-slate-500">No lists yet. Create one under Lists.</p>
                            )}
                            <div className="flex flex-wrap gap-2">
                                {lists.map((list) => (
                                    <label
                                        key={list.id}
                                        className="flex items-center gap-2 rounded-lg border border-slate-200 px-3 py-1.5 text-sm"
                                    >
                                        <input
                                            type="checkbox"
                                            checked={data.list_ids.includes(list.id)}
                                            onChange={() => toggleList(list.id)}
                                        />
                                        {list.name}
                                    </label>
                                ))}
                            </div>
                            {errors.list_ids && <p className="text-xs text-rose-600">{errors.list_ids}</p>}
                        </fieldset>

                        <fieldset className="space-y-2">
                            <legend className="text-sm font-medium text-slate-700">Tags</legend>
                            {tags.length === 0 && (
                                <p className="text-sm text-slate-500">No tags yet. Create one under Tags.</p>
                            )}
                            <div className="flex flex-wrap gap-2">
                                {tags.map((tag) => (
                                    <label
                                        key={tag.id}
                                        className="flex items-center gap-2 rounded-lg border border-slate-200 px-3 py-1.5 text-sm"
                                    >
                                        <input
                                            type="checkbox"
                                            checked={data.tag_ids.includes(tag.id)}
                                            onChange={() => toggleTag(tag.id)}
                                        />
                                        <TagPill tag={tag} />
                                    </label>
                                ))}
                            </div>
                            {errors.tag_ids && <p className="text-xs text-rose-600">{errors.tag_ids}</p>}
                        </fieldset>

                        <label className="flex items-center gap-2 text-sm text-slate-700">
                            <input
                                type="checkbox"
                                checked={data.subscribed}
                                onChange={(event) => setData('subscribed', event.target.checked)}
                            />
                            Subscribed to broadcasts
                        </label>

                        <div className="flex gap-2">
                            <Button type="submit" disabled={processing}>
                                {contact ? 'Save changes' : 'Add contact'}
                            </Button>
                            <LinkButton href={path('/contacts')} variant="secondary">
                                Cancel
                            </LinkButton>
                        </div>
                    </div>
                </Card>
            </form>
        </AppLayout>
    );
}

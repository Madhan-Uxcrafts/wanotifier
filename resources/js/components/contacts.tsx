import { router, useForm } from '@inertiajs/react';
import { type FormEvent, useId, useState } from 'react';

import { Button, Field, Input, Select, TagPill } from '@/components/ui';
import { countries, joinPhone, type Phone, splitPhone, typePhone } from '@/countries';
import { useCompany } from '@/hooks/useCompany';
import type { Contact, ContactList, Tag } from '@/types';

/** What WhatsApp shows of someone next to their name: their number, or their username when they keep it private. */
export function whatsAppHandle(contact: Contact) {
    if (contact.phone) {
        return `+${contact.phone}`;
    }

    return contact.username ? `@${contact.username}` : 'Number is private';
}

export function Avatar({ contact }: { contact: Contact }) {
    if (contact.picture_path) {
        return (
            <img
                src={`/storage/${contact.picture_path}`}
                alt=""
                className="size-9 shrink-0 rounded-full object-cover"
            />
        );
    }

    const initials = contact.name
        .split(/\s+/)
        .slice(0, 2)
        .map((word) => word.charAt(0).toUpperCase())
        .join('');

    return (
        <span
            aria-hidden
            className="flex size-9 shrink-0 items-center justify-center rounded-full bg-violet-100 text-xs font-semibold text-violet-800"
        >
            {initials}
        </span>
    );
}

function PhoneInput({ value, onChange }: { value: string; onChange: (value: string) => void }) {
    const [phone, setPhone] = useState(() => splitPhone(value));

    function change(next: Phone) {
        setPhone(next);
        onChange(joinPhone(next));
    }

    return (
        <span className="flex gap-2">
            <Select
                aria-label="Country code"
                value={phone.iso}
                onChange={(event) => change({ ...phone, iso: event.target.value })}
                className="max-w-48"
            >
                {countries.map((country) => (
                    <option key={country.iso} value={country.iso}>
                        +{country.code} {country.name}
                    </option>
                ))}
            </Select>
            <Input
                type="tel"
                aria-label="WhatsApp number"
                placeholder="81234 56789"
                value={phone.number}
                onChange={(event) => change(typePhone(phone, event.target.value))}
            />
        </span>
    );
}

/** Toggles records on and off, and adds a new one without leaving the page. */
export function RecordPicker<T extends ContactList | Tag>({
    kind,
    label,
    hint,
    records,
    selected,
    multiple = true,
    error,
    onChange,
}: {
    kind: 'list' | 'tag';
    label: string;
    hint?: string;
    records: T[];
    selected: number[];
    multiple?: boolean;
    error?: string;
    onChange: (ids: number[]) => void;
}) {
    const { company, path } = useCompany();
    const [name, setName] = useState<string | null>(null);
    const [nameError, setNameError] = useState('');

    function toggle(id: number) {
        if (selected.includes(id)) {
            onChange(selected.filter((item) => item !== id));
        } else {
            onChange(multiple ? [...selected, id] : [id]);
        }
    }

    function add() {
        const prop = kind === 'list' ? 'lists' : 'tags';
        const uri = path(kind === 'list' ? '/contact-lists' : '/tags');

        router.post(uri, kind === 'list' ? { name } : { name, color: 'sky' }, {
            preserveState: true,
            preserveScroll: true,
            onError: (errors) => setNameError(errors.name ?? 'This name could not be added.'),
            onSuccess: (page) => {
                const added = (page.props[prop] as T[]).find((record) => record.name === name?.trim());
                if (added) {
                    onChange(multiple ? [...selected, added.id] : [added.id]);
                }
                setName(null);
                setNameError('');
            },
        });
    }

    return (
        <fieldset className="space-y-2">
            <legend className="text-sm font-medium text-slate-700">{label}</legend>
            <div className="flex max-h-32 flex-wrap items-center gap-2 overflow-y-auto">
                {records.map((record) => (
                    <label
                        key={record.id}
                        className="flex items-center gap-2 rounded-lg border border-slate-200 px-3 py-1.5 text-sm has-checked:border-emerald-500 has-checked:bg-emerald-50"
                    >
                        <input
                            type="checkbox"
                            checked={selected.includes(record.id)}
                            onChange={() => toggle(record.id)}
                        />
                        {'color' in record ? <TagPill tag={record} /> : record.name}
                    </label>
                ))}
                {company.can_manage && name === null && (
                    <button
                        type="button"
                        onClick={() => setName('')}
                        className="px-2 py-1.5 text-sm text-emerald-700 hover:underline"
                    >
                        + New {kind}
                    </button>
                )}
            </div>
            {name !== null && (
                <div className="flex gap-2">
                    <Input
                        autoFocus
                        aria-label={`New ${kind} name`}
                        placeholder={`New ${kind} name`}
                        value={name}
                        onChange={(event) => setName(event.target.value)}
                        onKeyDown={(event) => {
                            if (event.key === 'Enter') {
                                event.preventDefault();
                                add();
                            }
                        }}
                    />
                    <Button type="button" variant="secondary" disabled={!name.trim()} onClick={add}>
                        Add
                    </Button>
                    <Button type="button" variant="secondary" onClick={() => setName(null)}>
                        Cancel
                    </Button>
                </div>
            )}
            {(nameError || error) && <p className="text-xs text-rose-600">{nameError || error}</p>}
            {hint && <p className="text-xs text-slate-500">{hint}</p>}
        </fieldset>
    );
}

interface ContactFormProps {
    contact: Contact | null;
    lists: ContactList[];
    tags: Tag[];
    attributeNames: string[];
    onSaved?: () => void;
}

export function ContactForm({ contact, lists, tags, attributeNames, onSaved }: ContactFormProps) {
    const { path } = useCompany();
    const nameOptions = useId();
    const lastName = contact?.last_name ?? '';
    const { data, setData, post, put, processing, errors } = useForm({
        first_name: contact ? contact.name.slice(0, contact.name.length - lastName.length).trim() : '',
        last_name: lastName,
        phone: contact?.phone ? `+${contact.phone}` : '',
        email: contact?.email ?? '',
        subscribed: contact?.subscribed ?? true,
        picture: null as File | null,
        remove_picture: false,
        list_ids: contact?.contact_lists?.map((list) => list.id) ?? ([] as number[]),
        tag_ids: contact?.tags?.map((tag) => tag.id) ?? ([] as number[]),
        attributes: contact?.custom_attributes?.map(({ name, value }) => ({ name, value })) ?? [],
    });
    const fieldErrors = errors as Record<string, string | undefined>;

    function submit(event: FormEvent) {
        event.preventDefault();
        const options = { preserveScroll: true, onSuccess: onSaved };

        if (contact) {
            put(path(`/contacts/${contact.id}`), options);
        } else {
            post(path('/contacts'), options);
        }
    }

    function setAttribute(index: number, change: Partial<{ name: string; value: string }>) {
        setData(
            'attributes',
            data.attributes.map((item, position) => (position === index ? { ...item, ...change } : item)),
        );
    }

    return (
        <form onSubmit={submit} className="space-y-5">
            <Field label="Contact picture" error={errors.picture} hint="JPEG or PNG, up to 5 MB.">
                <Input
                    type="file"
                    accept="image/jpeg,image/png"
                    onChange={(event) => setData('picture', event.target.files?.[0] ?? null)}
                />
            </Field>
            {contact?.picture_path && !data.picture && (
                <label className="flex items-center gap-2 text-sm text-slate-600">
                    <input
                        type="checkbox"
                        checked={data.remove_picture}
                        onChange={(event) => setData('remove_picture', event.target.checked)}
                    />
                    Remove the current picture
                </label>
            )}

            <div className="grid gap-5 sm:grid-cols-2">
                <Field label="First name" error={errors.first_name}>
                    <Input value={data.first_name} onChange={(event) => setData('first_name', event.target.value)} />
                </Field>
                <Field label="Last name" error={errors.last_name}>
                    <Input value={data.last_name} onChange={(event) => setData('last_name', event.target.value)} />
                </Field>
                <Field label="Status" error={errors.subscribed} hint="Broadcasts are only sent to subscribed contacts.">
                    <Select
                        value={data.subscribed ? 'subscribed' : 'unsubscribed'}
                        onChange={(event) => setData('subscribed', event.target.value === 'subscribed')}
                    >
                        <option value="subscribed">Subscribed</option>
                        <option value="unsubscribed">Unsubscribed</option>
                    </Select>
                </Field>
                <Field label="Email (optional)" error={errors.email}>
                    <Input type="email" value={data.email} onChange={(event) => setData('email', event.target.value)} />
                </Field>
            </div>
            <Field
                label="WhatsApp number"
                error={errors.phone}
                hint={
                    contact?.wa_user_id && !contact.phone
                        ? 'WhatsApp keeps this number private. You can answer without it, so only add it if they gave it to you.'
                        : undefined
                }
            >
                <PhoneInput value={data.phone} onChange={(phone) => setData('phone', phone)} />
            </Field>

            <RecordPicker
                kind="list"
                label="Contact lists"
                hint="Contacts without a list go to the default list."
                records={lists}
                selected={data.list_ids}
                error={errors.list_ids}
                onChange={(ids) => setData('list_ids', ids)}
            />
            <RecordPicker
                kind="tag"
                label="Contact tags"
                records={tags}
                selected={data.tag_ids}
                error={errors.tag_ids}
                onChange={(ids) => setData('tag_ids', ids)}
            />

            <fieldset className="space-y-2">
                <legend className="text-sm font-medium text-slate-700">Custom attributes</legend>
                <datalist id={nameOptions}>
                    {attributeNames.map((name) => (
                        <option key={name} value={name} />
                    ))}
                </datalist>
                {data.attributes.map((attribute, index) => {
                    const error = fieldErrors[`attributes.${index}.name`] ?? fieldErrors[`attributes.${index}.value`];

                    return (
                        <div key={index}>
                            <div className="flex gap-2">
                                <Input
                                    aria-label="Attribute name"
                                    placeholder="city"
                                    list={nameOptions}
                                    value={attribute.name}
                                    onChange={(event) =>
                                        setAttribute(index, {
                                            name: event.target.value.toLowerCase().replace(/[^a-z0-9_]/g, '_'),
                                        })
                                    }
                                />
                                <Input
                                    aria-label="Attribute value"
                                    placeholder="Pune"
                                    value={attribute.value}
                                    onChange={(event) => setAttribute(index, { value: event.target.value })}
                                />
                                <Button
                                    type="button"
                                    variant="secondary"
                                    aria-label="Remove attribute"
                                    onClick={() =>
                                        setData(
                                            'attributes',
                                            data.attributes.filter((_, position) => position !== index),
                                        )
                                    }
                                >
                                    ×
                                </Button>
                            </div>
                            {error && <p className="mt-1 text-xs text-rose-600">{error}</p>}
                        </div>
                    );
                })}
                <Button
                    type="button"
                    variant="secondary"
                    onClick={() => setData('attributes', [...data.attributes, { name: '', value: '' }])}
                >
                    + Add
                </Button>
            </fieldset>

            <div className="flex justify-end">
                <Button type="submit" disabled={processing}>
                    {contact ? 'Update contact' : 'Add contact'}
                </Button>
            </div>
        </form>
    );
}

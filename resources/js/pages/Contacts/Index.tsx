import { router, useForm } from '@inertiajs/react';
import { type FormEvent, useRef, useState } from 'react';

import { VariableInput } from '@/components/VariableInput';
import { Avatar, ContactForm } from '@/components/contacts';
import {
    Badge,
    Button,
    Card,
    Dialog,
    EmptyState,
    Field,
    Input,
    LinkButton,
    MessagePreview,
    PageSize,
    Pagination,
    Select,
    SortButton,
    TagPill,
} from '@/components/ui';
import { useCompany } from '@/hooks/useCompany';
import AppLayout from '@/layouts/AppLayout';
import {
    type Contact,
    type ContactList,
    type MessageTemplate,
    type Paginator,
    type Tag,
    formatDay,
    renderBody,
    variableCount,
} from '@/types';

type Sort = 'status' | 'created' | 'modified';

interface Filters {
    search: string;
    list: number | null;
    tags: number[];
    subscribed: boolean | null;
    saved: boolean | null;
    sort: Sort;
    direction: 'asc' | 'desc';
    per_page: number;
}

interface Props {
    contacts: Paginator<Contact>;
    total: number;
    lists: ContactList[];
    tags: Tag[];
    templates: MessageTemplate[];
    attribute_names: string[];
    filters: Filters;
}

const bulkActions = [
    { label: 'Delete', actions: [['delete', 'Delete contacts']] },
    {
        label: 'List actions',
        actions: [
            ['add_to_list', 'Add to list'],
            ['move_to_list', 'Move to list'],
            ['remove_from_list', 'Remove from list'],
        ],
    },
    {
        label: 'Tag actions',
        actions: [
            ['add_tag', 'Add tag'],
            ['remove_tag', 'Remove tag'],
        ],
    },
    {
        label: 'Status actions',
        actions: [
            ['subscribe', 'Mark as subscribed'],
            ['unsubscribe', 'Mark as unsubscribed'],
        ],
    },
    { label: 'Save actions', actions: [['save', 'Save the unsaved contacts']] },
];

export default function Index({ contacts, total, lists, tags, templates, attribute_names, filters }: Props) {
    const { company, path } = useCompany();
    const [search, setSearch] = useState(filters.search);
    const [selected, setSelected] = useState<number[]>([]);
    const [everyone, setEveryone] = useState(false);
    const [editing, setEditing] = useState<Contact | 'new' | null>(null);
    const [messaging, setMessaging] = useState<Contact | null>(null);
    const searchTimer = useRef<number>(undefined);
    const pageIds = contacts.data.map((contact) => contact.id);
    const pageSelected = pageIds.length > 0 && pageIds.every((id) => selected.includes(id));

    function clearSelection() {
        setSelected([]);
        setEveryone(false);
    }

    function filter(change: Partial<Filters>) {
        const next = { ...filters, search, ...change };
        window.clearTimeout(searchTimer.current);
        clearSelection();

        router.get(
            path('/contacts'),
            Object.fromEntries(Object.entries(next).filter(([, value]) => value !== null && value !== '')),
            { preserveState: true, preserveScroll: true, replace: true },
        );
    }

    function typeSearch(value: string) {
        setSearch(value);
        window.clearTimeout(searchTimer.current);
        searchTimer.current = window.setTimeout(() => filter({ search: value }), 300);
    }

    function sortBy(sort: Sort) {
        filter({ sort, direction: filters.sort === sort && filters.direction === 'desc' ? 'asc' : 'desc' });
    }

    function sortDirection(sort: Sort) {
        return filters.sort === sort ? filters.direction : null;
    }

    function toggle(id: number) {
        setEveryone(false);
        setSelected(selected.includes(id) ? selected.filter((item) => item !== id) : [...selected, id]);
    }

    function destroy(contact: Contact) {
        if (confirm(`Delete ${contact.name}? Their message history is deleted too.`)) {
            router.delete(path(`/contacts/${contact.id}`), { preserveScroll: true, onSuccess: clearSelection });
        }
    }

    return (
        <AppLayout
            title="Contacts"
            actions={
                <>
                    {company.can_manage && (
                        <LinkButton href={path('/contact-imports')} variant="secondary">
                            Import / Export
                        </LinkButton>
                    )}
                    <Button onClick={() => setEditing('new')}>Add new contact</Button>
                </>
            }
        >
            <Select
                aria-label="Contact list"
                value={filters.list ?? ''}
                onChange={(event) => filter({ list: event.target.value ? Number(event.target.value) : null })}
                className="max-w-xs"
            >
                <option value="">All contacts ({total.toLocaleString()})</option>
                {lists.map((list) => (
                    <option key={list.id} value={list.id}>
                        {list.name} ({(list.contacts_count ?? 0).toLocaleString()})
                    </option>
                ))}
            </Select>

            <Card>
                <div className="space-y-4">
                    <div className="flex flex-wrap items-center gap-3">
                        <Input
                            type="search"
                            placeholder="Search name, number or email"
                            aria-label="Search contacts"
                            value={search}
                            onChange={(event) => typeSearch(event.target.value)}
                            className="max-w-60"
                        />
                        {contacts.total > 0 && (
                            <label className="flex items-center gap-2 rounded-lg border border-slate-300 px-3 py-2 text-sm">
                                <input
                                    type="checkbox"
                                    checked={everyone}
                                    onChange={(event) => {
                                        setEveryone(event.target.checked);
                                        setSelected(event.target.checked ? pageIds : []);
                                    }}
                                />
                                Select all {contacts.total.toLocaleString()} contacts
                            </label>
                        )}

                        <div className="ml-auto flex flex-wrap gap-2">
                            {selected.length > 0 ? (
                                <BulkActions
                                    count={everyone ? contacts.total : selected.length}
                                    lists={lists}
                                    tags={tags}
                                    payload={
                                        everyone
                                            ? { all: true, filters: appliedFilters(filters) }
                                            : { contact_ids: selected }
                                    }
                                    onDone={clearSelection}
                                />
                            ) : (
                                <>
                                    <TagFilter
                                        tags={tags}
                                        selected={filters.tags}
                                        onChange={(ids) => filter({ tags: ids })}
                                    />
                                    <StatusFilter filters={filters} onChange={filter} />
                                </>
                            )}
                        </div>
                    </div>

                    {contacts.data.length === 0 ? (
                        <EmptyState title="No contacts found">
                            Add contacts one by one, or import them from a CSV file.
                        </EmptyState>
                    ) : (
                        <div className="overflow-x-auto">
                            <table className="w-full text-left text-sm">
                                <thead className="border-b border-slate-200 text-xs text-slate-500 uppercase">
                                    <tr>
                                        <th className="w-8 py-2 pr-3">
                                            <input
                                                type="checkbox"
                                                aria-label="Select this page"
                                                checked={pageSelected}
                                                onChange={() => {
                                                    setEveryone(false);
                                                    setSelected(pageSelected ? [] : pageIds);
                                                }}
                                            />
                                        </th>
                                        <th className="py-2 pr-4 font-medium">Name</th>
                                        <th className="py-2 pr-4 font-medium">
                                            <SortButton
                                                label="Status"
                                                direction={sortDirection('status')}
                                                onClick={() => sortBy('status')}
                                            />
                                        </th>
                                        <th className="py-2 pr-4 font-medium">Tags</th>
                                        <th className="py-2 pr-4 font-medium">
                                            <SortButton
                                                label="Created"
                                                direction={sortDirection('created')}
                                                onClick={() => sortBy('created')}
                                            />
                                        </th>
                                        <th className="py-2 pr-4 font-medium">
                                            <SortButton
                                                label="Last modified"
                                                direction={sortDirection('modified')}
                                                onClick={() => sortBy('modified')}
                                            />
                                        </th>
                                        <th className="py-2" />
                                    </tr>
                                </thead>
                                <tbody className="divide-y divide-slate-100">
                                    {contacts.data.map((contact) => (
                                        <tr key={contact.id}>
                                            <td className="py-2.5 pr-3">
                                                <input
                                                    type="checkbox"
                                                    aria-label={`Select ${contact.name}`}
                                                    checked={selected.includes(contact.id)}
                                                    onChange={() => toggle(contact.id)}
                                                />
                                            </td>
                                            <td className="py-2.5 pr-4">
                                                <button
                                                    type="button"
                                                    onClick={() => setEditing(contact)}
                                                    className="flex items-center gap-3 text-left"
                                                >
                                                    <Avatar contact={contact} />
                                                    <span>
                                                        <span className="block font-medium text-emerald-700 hover:underline">
                                                            {contact.name}
                                                        </span>
                                                        <span className="block text-xs text-slate-500 tabular-nums">
                                                            +{contact.phone}
                                                        </span>
                                                    </span>
                                                </button>
                                            </td>
                                            <td className="py-2.5 pr-4 whitespace-nowrap">
                                                <Badge status={contact.subscribed ? 'subscribed' : 'unsubscribed'} />
                                                {!contact.saved && (
                                                    <span className="ml-1 rounded-full bg-amber-100 px-2 py-0.5 text-xs font-medium text-amber-800">
                                                        Unsaved
                                                    </span>
                                                )}
                                            </td>
                                            <td className="py-2.5 pr-4">
                                                <span className="flex flex-wrap gap-1">
                                                    {contact.tags?.length
                                                        ? contact.tags.map((tag) => <TagPill key={tag.id} tag={tag} />)
                                                        : '—'}
                                                </span>
                                            </td>
                                            <td className="py-2.5 pr-4 whitespace-nowrap">
                                                {formatDay(contact.created_at)}
                                            </td>
                                            <td className="py-2.5 pr-4 whitespace-nowrap">
                                                {formatDay(contact.updated_at)}
                                            </td>
                                            <td className="space-x-3 py-2.5 text-right whitespace-nowrap">
                                                <button
                                                    type="button"
                                                    onClick={() =>
                                                        router.post(path('/conversations'), { contact_id: contact.id })
                                                    }
                                                    className="text-emerald-700 hover:underline"
                                                >
                                                    Chat
                                                </button>
                                                <button
                                                    type="button"
                                                    onClick={() => setMessaging(contact)}
                                                    className="text-emerald-700 hover:underline"
                                                >
                                                    Template
                                                </button>
                                                {company.can_manage && (
                                                    <button
                                                        type="button"
                                                        onClick={() => destroy(contact)}
                                                        className="text-rose-600 hover:underline"
                                                    >
                                                        Delete
                                                    </button>
                                                )}
                                            </td>
                                        </tr>
                                    ))}
                                </tbody>
                            </table>
                        </div>
                    )}

                    <div className="flex flex-wrap items-center justify-between gap-3">
                        <PageSize value={filters.per_page} onChange={(size) => filter({ per_page: size })} />
                        <p className="text-sm text-slate-500">
                            Showing {contacts.from ?? 0} to {contacts.to ?? 0} of {contacts.total.toLocaleString()}{' '}
                            entries
                        </p>
                        <Pagination paginator={contacts} />
                    </div>
                </div>
            </Card>

            {editing && (
                <Dialog
                    title={editing === 'new' ? 'Add new contact' : 'Update contact'}
                    onClose={() => setEditing(null)}
                >
                    <ContactForm
                        contact={editing === 'new' ? null : editing}
                        lists={lists}
                        tags={tags}
                        attributeNames={attribute_names}
                        onSaved={() => setEditing(null)}
                    />
                </Dialog>
            )}
            {messaging && (
                <TemplateDialog
                    contact={messaging}
                    templates={templates}
                    attributes={attribute_names}
                    onClose={() => setMessaging(null)}
                />
            )}
        </AppLayout>
    );
}

function appliedFilters({ search, list, tags, subscribed, saved }: Filters) {
    return { search, list, tags, subscribed, saved };
}

function BulkActions({
    count,
    lists,
    tags,
    payload,
    onDone,
}: {
    count: number;
    lists: ContactList[];
    tags: Tag[];
    payload: { contact_ids: number[] } | { all: true; filters: ReturnType<typeof appliedFilters> };
    onDone: () => void;
}) {
    const { company, path } = useCompany();
    const [action, setAction] = useState('');
    const [target, setTarget] = useState('');
    const [processing, setProcessing] = useState(false);
    const [error, setError] = useState('');
    const availableActions = bulkActions.filter((group) => company.can_manage || group.label !== 'Delete');
    const needsList = action.endsWith('_list');
    const needsTag = action.endsWith('_tag');

    function apply() {
        if (action === 'delete' && !confirm(`Delete ${count} contacts? Their message history is deleted too.`)) {
            return;
        }

        router.post(
            path('/contacts/bulk-actions'),
            {
                action,
                contact_list_id: needsList ? Number(target) : null,
                tag_id: needsTag ? Number(target) : null,
                ...payload,
            },
            {
                preserveScroll: true,
                preserveState: true,
                onStart: () => {
                    setProcessing(true);
                    setError('');
                },
                onError: (errors) => setError(Object.values(errors)[0]),
                onFinish: () => setProcessing(false),
                onSuccess: onDone,
            },
        );
    }

    return (
        <>
            <span className="self-center text-sm text-slate-500">{count.toLocaleString()} selected</span>
            <Select
                aria-label="Bulk action"
                value={action}
                onChange={(event) => {
                    setAction(event.target.value);
                    setTarget('');
                }}
                className="max-w-56"
            >
                <option value="">Select a bulk action</option>
                {availableActions.map((group) => (
                    <optgroup key={group.label} label={group.label}>
                        {group.actions.map(([value, label]) => (
                            <option key={value} value={value}>
                                {label}
                            </option>
                        ))}
                    </optgroup>
                ))}
            </Select>
            {(needsList || needsTag) && (
                <Select
                    aria-label={needsList ? 'List' : 'Tag'}
                    value={target}
                    onChange={(event) => setTarget(event.target.value)}
                    className="max-w-44"
                >
                    <option value="">{needsList ? 'Select a list' : 'Select a tag'}</option>
                    {(needsList ? lists : tags).map((record) => (
                        <option key={record.id} value={record.id}>
                            {record.name}
                        </option>
                    ))}
                </Select>
            )}
            <Button disabled={processing || !action || ((needsList || needsTag) && !target)} onClick={apply}>
                Apply
            </Button>
            {error && <p className="w-full text-right text-sm text-rose-600">{error}</p>}
        </>
    );
}

const menu = 'cursor-pointer rounded-lg border border-slate-300 px-3 py-2 text-sm text-slate-700 hover:bg-slate-50';
const menuPanel =
    'absolute right-0 z-10 mt-1 max-h-72 w-56 space-y-2 overflow-y-auto rounded-lg border border-slate-200 bg-white p-3 text-sm shadow-lg';

function TagFilter({
    tags,
    selected,
    onChange,
}: {
    tags: Tag[];
    selected: number[];
    onChange: (ids: number[]) => void;
}) {
    return (
        <details className="relative">
            <summary className={menu}>Filter by tags{selected.length > 0 && ` (${selected.length})`}</summary>
            <div className={menuPanel}>
                {tags.length === 0 && <p className="text-slate-500">No tags yet</p>}
                {tags.map((tag) => (
                    <label key={tag.id} className="flex items-center gap-2">
                        <input
                            type="checkbox"
                            checked={selected.includes(tag.id)}
                            onChange={() =>
                                onChange(
                                    selected.includes(tag.id)
                                        ? selected.filter((id) => id !== tag.id)
                                        : [...selected, tag.id],
                                )
                            }
                        />
                        <TagPill tag={tag} />
                    </label>
                ))}
            </div>
        </details>
    );
}

function StatusFilter({ filters, onChange }: { filters: Filters; onChange: (change: Partial<Filters>) => void }) {
    const active = [filters.subscribed, filters.saved].filter((value) => value !== null).length;
    const groups = [
        { key: 'subscribed', title: 'Subscription status', options: { Subscribed: true, Unsubscribed: false } },
        { key: 'saved', title: 'Save status', options: { Saved: true, Unsaved: false } },
    ] as const;

    return (
        <details className="relative">
            <summary className={menu}>Filter by status{active > 0 && ` (${active})`}</summary>
            <div className={menuPanel}>
                {groups.map((group) => (
                    <fieldset key={group.key} className="space-y-1">
                        <legend className="text-xs font-medium text-slate-500">{group.title}</legend>
                        {Object.entries(group.options).map(([label, value]) => (
                            <label key={label} className="flex items-center gap-2">
                                <input
                                    type="checkbox"
                                    checked={filters[group.key] === value}
                                    onChange={() =>
                                        onChange({ [group.key]: filters[group.key] === value ? null : value })
                                    }
                                />
                                {label}
                            </label>
                        ))}
                    </fieldset>
                ))}
            </div>
        </details>
    );
}

function TemplateDialog({
    contact,
    templates,
    attributes,
    onClose,
}: {
    contact: Contact;
    templates: MessageTemplate[];
    attributes: string[];
    onClose: () => void;
}) {
    const { path } = useCompany();
    const { data, setData, post, processing, errors } = useForm({
        message_template_id: '',
        body_params: [] as string[],
    });
    const fieldErrors = errors as Record<string, string | undefined>;
    const template = templates.find((item) => String(item.id) === data.message_template_id);

    function choose(id: string) {
        const chosen = templates.find((item) => String(item.id) === id);
        setData({
            message_template_id: id,
            body_params: Array.from({ length: chosen ? variableCount(chosen.body) : 0 }, () => ''),
        });
    }

    function submit(event: FormEvent) {
        event.preventDefault();
        post(path(`/contacts/${contact.id}/template-messages`), { preserveScroll: true, onSuccess: onClose });
    }

    return (
        <Dialog title={`Send a template to ${contact.name}`} onClose={onClose}>
            {templates.length === 0 ? (
                <EmptyState title="No approved templates">
                    Meta must approve a template before you can send it.
                </EmptyState>
            ) : (
                <form onSubmit={submit} className="space-y-5">
                    <Field label="Message template" error={errors.message_template_id}>
                        <Select value={data.message_template_id} onChange={(event) => choose(event.target.value)}>
                            <option value="">Select a template</option>
                            {templates.map((item) => (
                                <option key={item.id} value={item.id}>
                                    {item.name} ({item.language})
                                </option>
                            ))}
                        </Select>
                    </Field>
                    {data.body_params.map((value, index) => (
                        <VariableInput
                            key={index}
                            label={`Variable {{${index + 1}}}`}
                            error={fieldErrors[`body_params.${index}`]}
                            attributes={attributes}
                            value={value}
                            onChange={(changed) =>
                                setData(
                                    'body_params',
                                    data.body_params.map((item, position) => (position === index ? changed : item)),
                                )
                            }
                        />
                    ))}
                    {errors.body_params && <p className="text-xs text-rose-600">{errors.body_params}</p>}
                    {template && (
                        <MessagePreview
                            header={template.header_text}
                            body={renderBody(template.body, data.body_params)}
                            footer={template.footer}
                            buttons={template.buttons}
                        />
                    )}
                    <div className="flex justify-end gap-2">
                        <Button type="button" variant="secondary" onClick={onClose}>
                            Close
                        </Button>
                        <Button type="submit" disabled={processing || !template}>
                            Send
                        </Button>
                    </div>
                </form>
            )}
        </Dialog>
    );
}

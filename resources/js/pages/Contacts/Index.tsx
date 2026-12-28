import { Link, router } from '@inertiajs/react';
import { type FormEvent, useState } from 'react';

import { Badge, Button, Card, EmptyState, Input, LinkButton, Pagination, Select, TagPill } from '@/components/ui';
import { useCompany } from '@/hooks/useCompany';
import AppLayout from '@/layouts/AppLayout';
import type { Contact, ContactList, Paginator, Tag } from '@/types';

interface Props {
    contacts: Paginator<Contact>;
    lists: ContactList[];
    tags: Tag[];
    search: string;
    list: number | null;
    tag: number | null;
}

export default function Index({ contacts, lists, tags, search, list, tag }: Props) {
    const { company, path } = useCompany();
    const [query, setQuery] = useState(search);

    function filter(params: { search?: string; list?: number | null; tag?: number | null }) {
        router.get(path('/contacts'), { search: query, list, tag, ...params }, { preserveState: true, replace: true });
    }

    function submit(event: FormEvent) {
        event.preventDefault();
        filter({ search: query });
    }

    function destroy(contact: Contact) {
        if (confirm(`Delete ${contact.name}? Their message history is deleted too.`)) {
            router.delete(path(`/contacts/${contact.id}`), { preserveScroll: true });
        }
    }

    return (
        <AppLayout
            title="Contacts"
            actions={
                <>
                    {company.can_manage && (
                        <LinkButton href={path('/contacts/import')} variant="secondary">
                            Import CSV
                        </LinkButton>
                    )}
                    <LinkButton href={path('/contacts/create')}>Add contact</LinkButton>
                </>
            }
        >
            <Card>
                <div className="space-y-4">
                    <form onSubmit={submit} className="flex flex-wrap gap-2">
                        <Input
                            type="search"
                            placeholder="Search by name or phone"
                            value={query}
                            onChange={(event) => setQuery(event.target.value)}
                            className="max-w-xs"
                        />
                        <Select
                            value={list ?? ''}
                            onChange={(event) =>
                                filter({ list: event.target.value ? Number(event.target.value) : null })
                            }
                            className="max-w-xs"
                        >
                            <option value="">All lists</option>
                            {lists.map((item) => (
                                <option key={item.id} value={item.id}>
                                    {item.name}
                                </option>
                            ))}
                        </Select>
                        <Select
                            value={tag ?? ''}
                            onChange={(event) =>
                                filter({ tag: event.target.value ? Number(event.target.value) : null })
                            }
                            className="max-w-xs"
                        >
                            <option value="">All tags</option>
                            {tags.map((item) => (
                                <option key={item.id} value={item.id}>
                                    {item.name}
                                </option>
                            ))}
                        </Select>
                        <Button type="submit" variant="secondary">
                            Search
                        </Button>
                    </form>

                    {contacts.data.length === 0 ? (
                        <EmptyState title="No contacts found">Add contacts one by one or import a CSV file.</EmptyState>
                    ) : (
                        <div className="overflow-x-auto">
                            <table className="w-full text-left text-sm">
                                <thead className="border-b border-slate-200 text-xs text-slate-500 uppercase">
                                    <tr>
                                        <th className="py-2 pr-4 font-medium">Name</th>
                                        <th className="py-2 pr-4 font-medium">Phone</th>
                                        <th className="py-2 pr-4 font-medium">Lists</th>
                                        <th className="py-2 pr-4 font-medium">Status</th>
                                        <th className="py-2" />
                                    </tr>
                                </thead>
                                <tbody className="divide-y divide-slate-100">
                                    {contacts.data.map((contact) => (
                                        <tr key={contact.id}>
                                            <td className="py-2.5 pr-4">
                                                <p className="font-medium">{contact.name}</p>
                                                {contact.email && (
                                                    <p className="text-xs text-slate-500">{contact.email}</p>
                                                )}
                                                {contact.tags && contact.tags.length > 0 && (
                                                    <div className="mt-1 flex flex-wrap gap-1">
                                                        {contact.tags.map((item) => (
                                                            <TagPill key={item.id} tag={item} />
                                                        ))}
                                                    </div>
                                                )}
                                            </td>
                                            <td className="py-2.5 pr-4 tabular-nums">+{contact.phone}</td>
                                            <td className="py-2.5 pr-4 text-slate-600">
                                                {contact.contact_lists?.map((item) => item.name).join(', ') || '—'}
                                            </td>
                                            <td className="py-2.5 pr-4">
                                                <Badge status={contact.subscribed ? 'subscribed' : 'unsubscribed'} />
                                            </td>
                                            <td className="py-2.5 text-right whitespace-nowrap">
                                                <Link
                                                    href={path('/conversations')}
                                                    method="post"
                                                    as="button"
                                                    data={{ contact_id: contact.id }}
                                                    className="mr-4 text-emerald-700 hover:underline"
                                                >
                                                    Message
                                                </Link>
                                                <Link
                                                    href={path(`/contacts/${contact.id}/edit`)}
                                                    className="text-emerald-700 hover:underline"
                                                >
                                                    Edit
                                                </Link>
                                                {company.can_manage && (
                                                    <button
                                                        onClick={() => destroy(contact)}
                                                        className="ml-4 text-rose-600 hover:underline"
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

                    <div className="flex items-center justify-between">
                        <p className="text-xs text-slate-500">{contacts.total.toLocaleString()} contacts</p>
                        <Pagination paginator={contacts} />
                    </div>
                </div>
            </Card>
        </AppLayout>
    );
}

import { router, useForm, usePage } from '@inertiajs/react';
import type { FormEvent } from 'react';

import { CopyField } from '@/components/code';
import { Button, Card, EmptyState, Field, Input, LinkButton } from '@/components/ui';
import { useCompany } from '@/hooks/useCompany';
import AppLayout from '@/layouts/AppLayout';
import { type ApiKey, formatDate } from '@/types';

export default function Index({ api_keys }: { api_keys: ApiKey[] }) {
    const { path } = useCompany();
    const { api_key: newKey } = usePage().flash;
    const { data, setData, post, processing, errors, reset } = useForm({ name: '' });

    function submit(event: FormEvent) {
        event.preventDefault();
        post(path('/api-keys'), { onSuccess: () => reset(), preserveScroll: true });
    }

    function revoke(key: ApiKey) {
        if (confirm(`Revoke "${key.name}"? Every system that uses it loses access at once.`)) {
            router.delete(path(`/api-keys/${key.id}`), { preserveScroll: true });
        }
    }

    return (
        <AppLayout
            title="Integrations"
            actions={
                <LinkButton href={path('/integrations/api')} variant="secondary">
                    API guide
                </LinkButton>
            }
        >
            {typeof newKey === 'string' && (
                <Card title="Your new API key">
                    <p className="mb-3 text-sm text-slate-600">
                        Copy it now and keep it somewhere safe. We store only a fingerprint of it, so it can't be shown
                        again.
                    </p>
                    <CopyField label="New API key" value={newKey} />
                </Card>
            )}

            <Card title="API keys">
                <p className="mb-4 text-sm text-slate-500">
                    A key lets another system read and change this company's contacts and send messages. Give each
                    system its own key, so you can revoke one without stopping the others.
                </p>

                <form onSubmit={submit} className="mb-6 flex flex-wrap items-start gap-3">
                    <div className="w-72">
                        <Field label="Name of the new key" error={errors.name}>
                            <Input
                                value={data.name}
                                placeholder="Online shop"
                                onChange={(event) => setData('name', event.target.value)}
                            />
                        </Field>
                    </div>
                    <Button type="submit" disabled={processing} className="mt-[1.625rem]">
                        Create key
                    </Button>
                </form>

                {api_keys.length === 0 ? (
                    <EmptyState title="No keys yet">Create one to connect your first system.</EmptyState>
                ) : (
                    <div className="overflow-x-auto">
                        <table className="w-full text-left text-sm">
                            <thead className="border-b border-slate-200 text-xs text-slate-500 uppercase">
                                <tr>
                                    <th className="py-2 pr-4 font-medium">Name</th>
                                    <th className="py-2 pr-4 font-medium">Key</th>
                                    <th className="py-2 pr-4 font-medium">Last used</th>
                                    <th className="py-2 pr-4 font-medium">Created</th>
                                    <th className="py-2" />
                                </tr>
                            </thead>
                            <tbody className="divide-y divide-slate-100">
                                {api_keys.map((key) => (
                                    <tr key={key.id}>
                                        <td className="py-2.5 pr-4 font-medium">{key.name}</td>
                                        <td className="py-2.5 pr-4 font-mono text-slate-500">…{key.last_four}</td>
                                        <td className="py-2.5 pr-4 text-slate-500">
                                            {key.last_used_at ? formatDate(key.last_used_at) : 'Never'}
                                        </td>
                                        <td className="py-2.5 pr-4 text-slate-500">{formatDate(key.created_at)}</td>
                                        <td className="py-2.5 text-right">
                                            <button
                                                onClick={() => revoke(key)}
                                                className="text-rose-600 hover:underline"
                                            >
                                                Revoke
                                            </button>
                                        </td>
                                    </tr>
                                ))}
                            </tbody>
                        </table>
                    </div>
                )}
            </Card>

            <div className="grid gap-6 md:grid-cols-2">
                <Card title="Triggered messages">
                    <p className="mb-4 text-sm text-slate-600">
                        Give another system a secret URL. Each time it calls the URL, a template goes out, such as an
                        order update.
                    </p>
                    <LinkButton href={path('/triggers')} variant="secondary">
                        Open triggered messages
                    </LinkButton>
                </Card>
                <Card title="Webhooks">
                    <p className="mb-4 text-sm text-slate-600">
                        Let us tell your systems when a message arrives, a delivery status changes, or a contact is
                        added or edited.
                    </p>
                    <LinkButton href={path('/webhooks')} variant="secondary">
                        Open webhooks
                    </LinkButton>
                </Card>
            </div>
        </AppLayout>
    );
}

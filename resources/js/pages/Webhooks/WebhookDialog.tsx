import { useForm } from '@inertiajs/react';
import type { FormEvent } from 'react';

import { Button, Dialog, Field, Input } from '@/components/ui';
import { useCompany } from '@/hooks/useCompany';
import type { Webhook, WebhookEvent } from '@/types';

const events: { value: WebhookEvent; label: string }[] = [
    { value: 'message.received', label: 'A contact writes to you' },
    { value: 'message.status', label: 'A message you sent is sent, delivered, read or fails' },
    { value: 'contact.created', label: 'A contact is added' },
    { value: 'contact.updated', label: 'A contact is changed' },
];

export function WebhookDialog({
    webhook,
    hasSecret = false,
    onClose,
}: {
    webhook?: Webhook;
    hasSecret?: boolean;
    onClose: () => void;
}) {
    const { path } = useCompany();
    const { data, setData, post, put, processing, errors } = useForm({
        url: webhook?.url ?? '',
        events: webhook?.events ?? events.map((event) => event.value),
        secret: '',
        remove_secret: false,
        active: webhook?.active ?? true,
    });

    function submit(event: FormEvent) {
        event.preventDefault();
        if (webhook) {
            put(path(`/webhooks/${webhook.id}`), { onSuccess: onClose });
        } else {
            post(path('/webhooks'));
        }
    }

    function toggle(event: WebhookEvent) {
        setData(
            'events',
            data.events.includes(event) ? data.events.filter((item) => item !== event) : [...data.events, event],
        );
    }

    return (
        <Dialog title={webhook ? 'Edit webhook' : 'New webhook'} onClose={onClose}>
            <form onSubmit={submit} className="space-y-5">
                <Field label="Address" error={errors.url} hint="It must start with https:// and be on the internet.">
                    <Input
                        value={data.url}
                        placeholder="https://example.com/whatsapp-events"
                        onChange={(event) => setData('url', event.target.value)}
                    />
                </Field>

                <fieldset className="space-y-2">
                    <legend className="text-sm font-medium text-slate-700">Tell this address when</legend>
                    {events.map((event) => (
                        <label key={event.value} className="flex items-center gap-2 text-sm text-slate-700">
                            <input
                                type="checkbox"
                                checked={data.events.includes(event.value)}
                                onChange={() => toggle(event.value)}
                            />
                            {event.label} <code className="text-xs text-slate-400">{event.value}</code>
                        </label>
                    ))}
                    {errors.events && <p className="text-xs text-rose-600">{errors.events}</p>}
                </fieldset>

                <Field
                    label="Signing secret (optional)"
                    error={errors.secret}
                    hint={
                        hasSecret
                            ? 'A secret is saved. Leave this empty to keep it.'
                            : 'At least 16 characters. Your system uses it to check that a request came from us.'
                    }
                >
                    <Input
                        type="password"
                        autoComplete="new-password"
                        value={data.secret}
                        disabled={data.remove_secret}
                        onChange={(event) => setData('secret', event.target.value)}
                    />
                </Field>
                {hasSecret && (
                    <label className="flex items-center gap-2 text-sm text-slate-700">
                        <input
                            type="checkbox"
                            checked={data.remove_secret}
                            onChange={(event) => setData('remove_secret', event.target.checked)}
                        />
                        Remove the secret and stop signing
                    </label>
                )}

                <label className="flex items-center gap-2 text-sm text-slate-700">
                    <input
                        type="checkbox"
                        checked={data.active}
                        onChange={(event) => setData('active', event.target.checked)}
                    />
                    Active
                </label>

                <Button type="submit" disabled={processing}>
                    {webhook ? 'Save changes' : 'Add webhook'}
                </Button>
            </form>
        </Dialog>
    );
}

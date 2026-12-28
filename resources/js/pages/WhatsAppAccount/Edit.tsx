import { router, useForm } from '@inertiajs/react';
import type { FormEvent } from 'react';

import { Badge, Button, Card, Field, Input } from '@/components/ui';
import { useCompany } from '@/hooks/useCompany';
import AppLayout from '@/layouts/AppLayout';

interface WhatsAppAccount {
    phone_number_id: string;
    business_account_id: string;
    app_id: string | null;
    verify_token: string;
}

export default function Edit({ account, webhook_url }: { account: WhatsAppAccount | null; webhook_url: string }) {
    const { path } = useCompany();
    const { data, setData, put, processing, errors, reset } = useForm({
        phone_number_id: account?.phone_number_id ?? '',
        business_account_id: account?.business_account_id ?? '',
        app_id: account?.app_id ?? '',
        access_token: '',
        app_secret: '',
    });
    const secretHint = account ? 'Saved. Leave blank to keep the current one.' : undefined;

    function submit(event: FormEvent) {
        event.preventDefault();
        put(path('/whatsapp-account'), { onSuccess: () => reset('access_token', 'app_secret') });
    }

    function disconnect() {
        if (confirm('Disconnect WhatsApp? Sending and receiving messages stops until you connect again.')) {
            router.delete(path('/whatsapp-account'));
        }
    }

    return (
        <AppLayout
            title="WhatsApp"
            actions={
                account && (
                    <>
                        <Badge status="active" />
                        <Button variant="secondary" onClick={disconnect}>
                            Disconnect
                        </Button>
                    </>
                )
            }
        >
            <div className="grid gap-6 lg:grid-cols-2">
                <Card title="Connection">
                    <form onSubmit={submit} className="space-y-5">
                        <p className="text-sm text-slate-600">
                            Find these in your Meta app, under WhatsApp and App settings. They are checked with Meta
                            when you save.
                        </p>
                        <Field label="Phone number ID" error={errors.phone_number_id}>
                            <Input
                                inputMode="numeric"
                                autoComplete="off"
                                value={data.phone_number_id}
                                onChange={(event) => setData('phone_number_id', event.target.value)}
                            />
                        </Field>
                        <Field label="WhatsApp Business account ID" error={errors.business_account_id}>
                            <Input
                                inputMode="numeric"
                                autoComplete="off"
                                value={data.business_account_id}
                                onChange={(event) => setData('business_account_id', event.target.value)}
                            />
                        </Field>
                        <Field
                            label="App ID (optional)"
                            error={errors.app_id}
                            hint="Needed to submit templates that have an image, video or document header."
                        >
                            <Input
                                inputMode="numeric"
                                autoComplete="off"
                                value={data.app_id}
                                onChange={(event) => setData('app_id', event.target.value)}
                            />
                        </Field>
                        <Field label="Access token" error={errors.access_token} hint={secretHint}>
                            <Input
                                type="password"
                                autoComplete="new-password"
                                value={data.access_token}
                                onChange={(event) => setData('access_token', event.target.value)}
                            />
                        </Field>
                        <Field label="App secret" error={errors.app_secret} hint={secretHint}>
                            <Input
                                type="password"
                                autoComplete="new-password"
                                value={data.app_secret}
                                onChange={(event) => setData('app_secret', event.target.value)}
                            />
                        </Field>
                        <Button type="submit" disabled={processing}>
                            {account ? 'Save changes' : 'Connect WhatsApp'}
                        </Button>
                    </form>
                </Card>

                <Card title="Webhook">
                    {account ? (
                        <div className="space-y-5">
                            <p className="text-sm text-slate-600">
                                In your Meta app, set these under WhatsApp, Configuration. Then subscribe to{' '}
                                <code>messages</code> and <code>message_template_status_update</code>.
                            </p>
                            <Field label="Callback URL">
                                <Input readOnly value={webhook_url} onFocus={(event) => event.target.select()} />
                            </Field>
                            <Field label="Verify token">
                                <Input
                                    readOnly
                                    value={account.verify_token}
                                    onFocus={(event) => event.target.select()}
                                />
                            </Field>
                        </div>
                    ) : (
                        <p className="text-sm text-slate-600">
                            Connect your number first. The address and verify token for incoming messages then show up
                            here.
                        </p>
                    )}
                </Card>
            </div>
        </AppLayout>
    );
}

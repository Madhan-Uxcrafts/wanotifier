import { useForm } from '@inertiajs/react';
import type { FormEvent } from 'react';

import { Button, Card, Field, Select } from '@/components/ui';
import { useCompany } from '@/hooks/useCompany';
import AppLayout from '@/layouts/AppLayout';

const waits = [
    { minutes: 15, label: 'After 15 minutes' },
    { minutes: 30, label: 'After 30 minutes' },
    { minutes: 60, label: 'After 1 hour' },
    { minutes: 240, label: 'After 4 hours' },
    { minutes: 1440, label: 'After a day' },
];

export default function Edit({ unread_email_minutes }: { unread_email_minutes: number | null }) {
    const { company, path } = useCompany();
    const { data, setData, put, processing, errors } = useForm({ unread_email_minutes });

    function submit(event: FormEvent) {
        event.preventDefault();
        put(path('/chat-notifications'));
    }

    return (
        <AppLayout title="My notifications">
            <div className="max-w-xl">
                <Card title="Unread chats">
                    <form onSubmit={submit} className="space-y-5">
                        <Field
                            label={`Email me about unread chats at ${company.name}`}
                            error={errors.unread_email_minutes}
                            hint="One email covers every chat you can see that has waited this long. You won't hear about the same messages twice."
                        >
                            <Select
                                value={data.unread_email_minutes ?? ''}
                                onChange={(event) =>
                                    setData('unread_email_minutes', Number(event.target.value) || null)
                                }
                            >
                                <option value="">Never</option>
                                {waits.map((wait) => (
                                    <option key={wait.minutes} value={wait.minutes}>
                                        {wait.label}
                                    </option>
                                ))}
                            </Select>
                        </Field>
                        <Button type="submit" disabled={processing}>
                            Save
                        </Button>
                    </form>
                </Card>
            </div>
        </AppLayout>
    );
}

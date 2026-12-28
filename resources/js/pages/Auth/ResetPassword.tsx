import { useForm } from '@inertiajs/react';
import type { FormEvent } from 'react';

import { NewPasswordFields } from '@/components/NewPasswordFields';
import { Button, Field, Input } from '@/components/ui';
import GuestLayout from '@/layouts/GuestLayout';

export default function ResetPassword({ token, email }: { token: string; email: string }) {
    const { data, setData, post, processing, errors, reset } = useForm({
        token,
        email,
        password: '',
        password_confirmation: '',
    });

    function submit(event: FormEvent) {
        event.preventDefault();
        post('/reset-password', { onFinish: () => reset('password', 'password_confirmation') });
    }

    return (
        <GuestLayout title="Choose a new password" description="This signs you out everywhere else.">
            <form onSubmit={submit} className="space-y-5">
                <Field label="Email" error={errors.email}>
                    <Input type="email" autoComplete="username" readOnly value={data.email} />
                </Field>
                <NewPasswordFields data={data} error={errors.password} onChange={setData} />
                <Button type="submit" disabled={processing} className="w-full">
                    Change password
                </Button>
            </form>
        </GuestLayout>
    );
}

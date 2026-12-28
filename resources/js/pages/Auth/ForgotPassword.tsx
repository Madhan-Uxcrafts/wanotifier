import { Link, useForm } from '@inertiajs/react';
import type { FormEvent } from 'react';

import { Button, Field, Input } from '@/components/ui';
import GuestLayout from '@/layouts/GuestLayout';

export default function ForgotPassword() {
    const { data, setData, post, processing, errors } = useForm({ email: '' });

    function submit(event: FormEvent) {
        event.preventDefault();
        post('/forgot-password');
    }

    return (
        <GuestLayout
            title="Forgot your password?"
            description="Enter your email and we'll send you a link to choose a new one."
            footer={
                <Link href="/login" className="font-medium text-emerald-700 hover:underline">
                    Back to sign in
                </Link>
            }
        >
            <form onSubmit={submit} className="space-y-5">
                <Field label="Email" error={errors.email}>
                    <Input
                        type="email"
                        autoComplete="username"
                        autoFocus
                        value={data.email}
                        onChange={(event) => setData('email', event.target.value)}
                    />
                </Field>
                <Button type="submit" disabled={processing} className="w-full">
                    Send reset link
                </Button>
            </form>
        </GuestLayout>
    );
}

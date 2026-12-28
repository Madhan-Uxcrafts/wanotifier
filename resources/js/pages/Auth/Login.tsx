import { Link, useForm, usePage } from '@inertiajs/react';
import type { FormEvent } from 'react';

import { Button, Field, Input } from '@/components/ui';
import GuestLayout from '@/layouts/GuestLayout';
import type { SharedProps } from '@/types';

export default function Login() {
    const { name } = usePage<SharedProps>().props;
    const { data, setData, post, processing, errors } = useForm({ email: '', password: '', remember: false });

    function submit(event: FormEvent) {
        event.preventDefault();
        post('/login', { onFinish: () => setData('password', '') });
    }

    return (
        <GuestLayout
            title={`Sign in to ${name}`}
            footer={
                <>
                    New here?{' '}
                    <Link href="/register" className="font-medium text-emerald-700 hover:underline">
                        Create a company account
                    </Link>
                </>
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

                <Field label="Password" error={errors.password}>
                    <Input
                        type="password"
                        autoComplete="current-password"
                        value={data.password}
                        onChange={(event) => setData('password', event.target.value)}
                    />
                </Field>

                <div className="flex items-center justify-between text-sm">
                    <label className="flex items-center gap-2 text-slate-600">
                        <input
                            type="checkbox"
                            checked={data.remember}
                            onChange={(event) => setData('remember', event.target.checked)}
                        />
                        Remember me
                    </label>
                    <Link href="/forgot-password" className="text-emerald-700 hover:underline">
                        Forgot password?
                    </Link>
                </div>

                <Button type="submit" disabled={processing} className="w-full">
                    Sign in
                </Button>
            </form>
        </GuestLayout>
    );
}

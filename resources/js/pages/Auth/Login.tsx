import { Head, useForm, usePage } from '@inertiajs/react';
import type { FormEvent } from 'react';

import { Button, Field, Input } from '@/components/ui';
import type { SharedProps } from '@/types';

export default function Login() {
    const { name } = usePage<SharedProps>().props;
    const { data, setData, post, processing, errors } = useForm({ email: '', password: '', remember: false });

    function submit(event: FormEvent) {
        event.preventDefault();
        post('/login', { onFinish: () => setData('password', '') });
    }

    return (
        <div className="flex min-h-screen items-center justify-center bg-slate-50 px-6">
            <Head title="Sign in" />

            <form
                onSubmit={submit}
                className="w-full max-w-sm space-y-5 rounded-xl border border-slate-200 bg-white p-8 shadow-sm"
            >
                <div className="space-y-1">
                    <h1 className="text-xl font-semibold text-slate-900">Sign in to {name}</h1>
                    <p className="text-sm text-slate-500">Use the account your administrator created for you.</p>
                </div>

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

                <label className="flex items-center gap-2 text-sm text-slate-600">
                    <input
                        type="checkbox"
                        checked={data.remember}
                        onChange={(event) => setData('remember', event.target.checked)}
                    />
                    Remember me
                </label>

                <Button type="submit" disabled={processing} className="w-full">
                    Sign in
                </Button>
            </form>
        </div>
    );
}

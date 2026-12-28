import { Link, useForm } from '@inertiajs/react';
import type { FormEvent } from 'react';

import { NewPasswordFields } from '@/components/NewPasswordFields';
import { Button, Field, Input } from '@/components/ui';
import GuestLayout from '@/layouts/GuestLayout';

export default function Register() {
    const { data, setData, post, processing, errors, reset } = useForm({
        company_name: '',
        name: '',
        email: '',
        password: '',
        password_confirmation: '',
    });

    function submit(event: FormEvent) {
        event.preventDefault();
        post('/register', { onFinish: () => reset('password', 'password_confirmation') });
    }

    return (
        <GuestLayout
            title="Create a company account"
            description="Joining a team that already uses the app? Ask them for an invitation instead."
            footer={
                <>
                    Already have an account?{' '}
                    <Link href="/login" className="font-medium text-emerald-700 hover:underline">
                        Sign in
                    </Link>
                </>
            }
        >
            <form onSubmit={submit} className="space-y-5">
                <Field label="Company name" error={errors.company_name}>
                    <Input
                        autoComplete="organization"
                        autoFocus
                        value={data.company_name}
                        onChange={(event) => setData('company_name', event.target.value)}
                    />
                </Field>
                <Field label="Your name" error={errors.name}>
                    <Input
                        autoComplete="name"
                        value={data.name}
                        onChange={(event) => setData('name', event.target.value)}
                    />
                </Field>
                <Field label="Work email" error={errors.email}>
                    <Input
                        type="email"
                        autoComplete="username"
                        value={data.email}
                        onChange={(event) => setData('email', event.target.value)}
                    />
                </Field>
                <NewPasswordFields data={data} error={errors.password} onChange={setData} />
                <Button type="submit" disabled={processing} className="w-full">
                    Create account
                </Button>
            </form>
        </GuestLayout>
    );
}

import { Link, useForm } from '@inertiajs/react';
import type { FormEvent } from 'react';

import { NewPasswordFields } from '@/components/NewPasswordFields';
import { Button, Field, Input } from '@/components/ui';
import GuestLayout from '@/layouts/GuestLayout';

interface Props {
    token: string;
    company_name: string;
    email: string;
    has_account: boolean;
    signed_in_as: string | null;
}

export default function Invitation({ token, company_name, email, has_account, signed_in_as }: Props) {
    const title = `Join ${company_name}`;

    if (signed_in_as && signed_in_as !== email) {
        return (
            <GuestLayout
                title={title}
                description={`This invitation is for ${email}, but you're signed in as ${signed_in_as}. Sign out, then open the link in the email again.`}
            >
                <Link href="/logout" method="post" as="button" className="text-sm text-emerald-700 hover:underline">
                    Sign out
                </Link>
            </GuestLayout>
        );
    }

    if (signed_in_as) {
        return <Accept token={token} title={title} email={email} />;
    }

    if (has_account) {
        return (
            <GuestLayout title={title} description={`Sign in as ${email} to accept this invitation.`}>
                <Link
                    href={`/invitations/${token}/acceptance`}
                    className="flex justify-center rounded-lg bg-emerald-600 px-4 py-2 text-sm font-medium text-white hover:bg-emerald-700"
                >
                    Sign in
                </Link>
            </GuestLayout>
        );
    }

    return <CreateAccount token={token} title={title} email={email} />;
}

function Accept({ token, title, email }: { token: string; title: string; email: string }) {
    const { post, processing } = useForm();

    function submit(event: FormEvent) {
        event.preventDefault();
        post(`/invitations/${token}/acceptance`);
    }

    return (
        <GuestLayout title={title} description={`You're signed in as ${email}.`}>
            <form onSubmit={submit}>
                <Button type="submit" disabled={processing} className="w-full">
                    Join the team
                </Button>
            </form>
        </GuestLayout>
    );
}

function CreateAccount({ token, title, email }: { token: string; title: string; email: string }) {
    const { data, setData, post, processing, errors, reset } = useForm({
        name: '',
        password: '',
        password_confirmation: '',
    });

    function submit(event: FormEvent) {
        event.preventDefault();
        post(`/invitations/${token}/account`, { onFinish: () => reset('password', 'password_confirmation') });
    }

    return (
        <GuestLayout title={title} description="Choose a password to create your account.">
            <form onSubmit={submit} className="space-y-5">
                <Field label="Email">
                    <Input type="email" autoComplete="username" readOnly value={email} />
                </Field>
                <Field label="Your name" error={errors.name}>
                    <Input
                        autoComplete="name"
                        autoFocus
                        value={data.name}
                        onChange={(event) => setData('name', event.target.value)}
                    />
                </Field>
                <NewPasswordFields data={data} error={errors.password} onChange={setData} />
                <Button type="submit" disabled={processing} className="w-full">
                    Join the team
                </Button>
            </form>
        </GuestLayout>
    );
}

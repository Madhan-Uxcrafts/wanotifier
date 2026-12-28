import { Link, useForm } from '@inertiajs/react';
import type { FormEvent } from 'react';

import { Button } from '@/components/ui';
import GuestLayout from '@/layouts/GuestLayout';

export default function VerifyEmail({ email }: { email: string }) {
    const { post, processing } = useForm();

    function submit(event: FormEvent) {
        event.preventDefault();
        post('/verify-email');
    }

    return (
        <GuestLayout
            title="Check your email"
            description={
                <>
                    We sent a link to <strong className="text-slate-700">{email}</strong>. Open it in this browser to
                    start using your account.
                </>
            }
            footer={
                <Link href="/logout" method="post" as="button" className="hover:underline">
                    Sign out
                </Link>
            }
        >
            <form onSubmit={submit}>
                <Button type="submit" disabled={processing} className="w-full">
                    Send a new link
                </Button>
            </form>
        </GuestLayout>
    );
}

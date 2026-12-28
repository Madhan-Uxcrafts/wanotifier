import { Link } from '@inertiajs/react';

import GuestLayout from '@/layouts/GuestLayout';

export default function NoCompany() {
    return (
        <GuestLayout
            title="You're not on a team"
            description="Your account isn't part of an active company. Ask your team to invite you, then open the link in the email."
            footer={
                <Link href="/logout" method="post" as="button" className="hover:underline">
                    Sign out
                </Link>
            }
        />
    );
}

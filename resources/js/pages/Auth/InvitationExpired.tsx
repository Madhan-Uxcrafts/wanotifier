import { Link } from '@inertiajs/react';

import GuestLayout from '@/layouts/GuestLayout';

export default function InvitationExpired() {
    return (
        <GuestLayout
            title="This invitation can't be used"
            description="It has expired, was cancelled or replaced, or was already accepted. Ask your team for a new one."
            footer={
                <Link href="/" className="font-medium text-emerald-700 hover:underline">
                    Go to the app
                </Link>
            }
        />
    );
}

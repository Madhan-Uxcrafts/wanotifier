import { usePage } from '@inertiajs/react';

export function FlashMessages() {
    const { success, error } = usePage().flash;

    return (
        <>
            {typeof success === 'string' && (
                <div
                    role="status"
                    className="rounded-lg border border-emerald-200 bg-emerald-50 px-4 py-3 text-sm text-emerald-900"
                >
                    {success}
                </div>
            )}
            {typeof error === 'string' && (
                <div
                    role="alert"
                    className="rounded-lg border border-rose-200 bg-rose-50 px-4 py-3 text-sm text-rose-900"
                >
                    {error}
                </div>
            )}
        </>
    );
}

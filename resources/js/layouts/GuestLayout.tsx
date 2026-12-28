import { Head, usePage } from '@inertiajs/react';
import type { ReactNode } from 'react';

import type { SharedProps } from '@/types';

/** The centered card for pages outside a company, such as signing in or accepting an invitation. */
export default function GuestLayout({
    title,
    description,
    footer,
    children,
}: {
    title: string;
    description?: ReactNode;
    footer?: ReactNode;
    children?: ReactNode;
}) {
    const { success, error } = usePage<SharedProps>().flash;

    return (
        <div className="flex min-h-screen items-center justify-center bg-slate-50 px-6 py-10">
            <Head title={title} />

            <main className="w-full max-w-sm space-y-5 rounded-xl border border-slate-200 bg-white p-8 shadow-sm">
                <div className="space-y-1">
                    <h1 className="text-xl font-semibold text-slate-900">{title}</h1>
                    {description && <p className="text-sm text-slate-500">{description}</p>}
                </div>

                {typeof success === 'string' && (
                    <p role="status" className="rounded-lg bg-emerald-50 px-3 py-2 text-sm text-emerald-900">
                        {success}
                    </p>
                )}
                {typeof error === 'string' && (
                    <p role="alert" className="rounded-lg bg-rose-50 px-3 py-2 text-sm text-rose-900">
                        {error}
                    </p>
                )}

                {children}

                {footer && <div className="text-center text-sm text-slate-500">{footer}</div>}
            </main>
        </div>
    );
}

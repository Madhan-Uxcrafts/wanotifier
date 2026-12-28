import { Head, Link, usePage } from '@inertiajs/react';
import type { ReactNode } from 'react';

import { FlashMessages } from '@/components/FlashMessages';
import type { SharedProps } from '@/types';

const navigation = [
    { uri: '/admin', label: 'Companies' },
    { uri: '/admin/actions', label: 'Log' },
];

export default function AdminLayout({ title, children }: { title: string; children: ReactNode }) {
    const { props, url } = usePage<SharedProps>();
    const current = url.split('?')[0];

    return (
        <div className="min-h-screen bg-slate-50 text-slate-900">
            <Head title={title} />

            <header className="bg-slate-900 text-slate-300">
                <div className="mx-auto flex max-w-6xl flex-wrap items-center gap-x-6 gap-y-2 px-6 py-3 text-sm font-medium">
                    <span className="font-semibold text-white">{props.name} admin</span>
                    <nav className="flex gap-1">
                        {navigation.map((item) => (
                            <Link
                                key={item.uri}
                                href={item.uri}
                                className={`rounded-lg px-3 py-2 ${current === item.uri ? 'bg-slate-800 text-white' : 'hover:text-white'}`}
                            >
                                {item.label}
                            </Link>
                        ))}
                    </nav>
                    <div className="ml-auto flex items-center gap-4">
                        {props.companies.length > 0 && (
                            <Link href="/" className="hover:text-white">
                                Back to my company
                            </Link>
                        )}
                        <Link href="/logout" method="post" as="button" className="hover:text-white">
                            Sign out
                        </Link>
                    </div>
                </div>
            </header>

            <main className="mx-auto max-w-6xl space-y-6 px-6 py-8">
                <h1 className="text-2xl font-semibold tracking-tight">{title}</h1>
                <FlashMessages />
                {children}
            </main>
        </div>
    );
}

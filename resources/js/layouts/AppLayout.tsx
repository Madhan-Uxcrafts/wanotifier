import { Head, Link, usePage } from '@inertiajs/react';
import type { ReactNode } from 'react';

import type { SharedProps } from '@/types';

const navigation = [
    { href: '/', label: 'Dashboard', match: (url: string) => url === '/' },
    { href: '/conversations', label: 'Inbox', match: (url: string) => url.startsWith('/conversations') },
    { href: '/contacts', label: 'Contacts', match: (url: string) => url.startsWith('/contacts') },
    { href: '/contact-lists', label: 'Lists', match: (url: string) => url.startsWith('/contact-lists') },
    { href: '/tags', label: 'Tags', match: (url: string) => url.startsWith('/tags') },
    { href: '/message-templates', label: 'Templates', match: (url: string) => url.startsWith('/message-templates') },
    { href: '/campaigns', label: 'Broadcasts', match: (url: string) => url.startsWith('/campaigns') },
    { href: '/auto-replies', label: 'Auto-replies', match: (url: string) => url.startsWith('/auto-replies') },
];

export default function AppLayout({
    title,
    actions,
    children,
}: {
    title: string;
    actions?: ReactNode;
    children: ReactNode;
}) {
    const page = usePage<SharedProps>();
    const { auth, name, whatsappConfigured, unreadConversations } = page.props;
    const { success, error } = page.flash;
    const path = page.url.split('?')[0];

    return (
        <div className="min-h-screen bg-slate-50 text-slate-900 lg:flex">
            <Head title={title} />

            <aside className="flex flex-col bg-slate-900 text-slate-300 lg:min-h-screen lg:w-60 lg:shrink-0">
                <div className="flex items-center gap-2 px-5 py-5">
                    <span className="flex size-8 items-center justify-center rounded-lg bg-emerald-500 text-sm font-bold text-white">
                        {name.charAt(0)}
                    </span>
                    <span className="font-semibold text-white">{name}</span>
                </div>

                <nav className="flex gap-1 overflow-x-auto px-3 lg:flex-col">
                    {navigation.map((item) => (
                        <Link
                            key={item.href}
                            href={item.href}
                            prefetch
                            className={`flex items-center justify-between gap-2 rounded-lg px-3 py-2 text-sm font-medium whitespace-nowrap ${item.match(path) ? 'bg-slate-800 text-white' : 'hover:bg-slate-800/60 hover:text-white'}`}
                        >
                            {item.label}
                            {item.href === '/conversations' && unreadConversations > 0 && (
                                <span className="rounded-full bg-emerald-500 px-1.5 text-xs font-semibold text-white tabular-nums">
                                    {unreadConversations}
                                </span>
                            )}
                        </Link>
                    ))}
                </nav>

                {auth.user && (
                    <div className="mt-auto hidden border-t border-slate-800 px-5 py-4 lg:block">
                        <p className="truncate text-sm font-medium text-white">{auth.user.name}</p>
                        <p className="truncate text-xs text-slate-400">{auth.user.email}</p>
                        <Link
                            href="/logout"
                            method="post"
                            as="button"
                            className="mt-3 text-xs text-slate-400 hover:text-white"
                        >
                            Sign out
                        </Link>
                    </div>
                )}
            </aside>

            <main className="min-w-0 flex-1">
                {!whatsappConfigured && (
                    <div className="border-b border-amber-200 bg-amber-50 px-6 py-2.5 text-sm text-amber-900">
                        WhatsApp isn't connected yet. Add your Cloud API credentials (<code>WHATSAPP_ACCESS_TOKEN</code>
                        , <code>WHATSAPP_PHONE_NUMBER_ID</code>) to the server's environment before sending.
                    </div>
                )}

                <div className="mx-auto max-w-6xl space-y-6 px-6 py-8">
                    <header className="flex flex-wrap items-center justify-between gap-4">
                        <h1 className="text-2xl font-semibold tracking-tight">{title}</h1>
                        {actions && <div className="flex items-center gap-2">{actions}</div>}
                    </header>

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

                    {children}
                </div>
            </main>
        </div>
    );
}

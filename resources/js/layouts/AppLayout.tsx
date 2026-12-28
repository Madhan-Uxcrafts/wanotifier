import { Head, Link, router, usePage } from '@inertiajs/react';
import type { ReactNode } from 'react';

import { FlashMessages } from '@/components/FlashMessages';
import { useCompany } from '@/hooks/useCompany';
import type { SharedProps } from '@/types';

const navigation = [
    { uri: '', label: 'Dashboard' },
    { uri: '/conversations', label: 'Inbox' },
    { uri: '/inbox-settings/edit', label: 'Inbox settings', nested: true, managersOnly: true },
    { uri: '/contacts', label: 'Contacts' },
    { uri: '/contact-lists', label: 'Lists', nested: true },
    { uri: '/tags', label: 'Tags', nested: true },
    { uri: '/smart-segments', label: 'Smart segments', nested: true },
    { uri: '/contact-imports', label: 'Import / Export', nested: true, managersOnly: true },
    { uri: '/message-templates', label: 'Templates' },
    { uri: '/campaigns', label: 'Broadcasts' },
    { uri: '/sequences', label: 'Sequences' },
    { uri: '/automations', label: 'Automations' },
    { uri: '/auto-replies', label: 'Auto-replies' },
    { uri: '/chatbots', label: 'Chatbots', managersOnly: true },
    { uri: '/quick-replies', label: 'Quick replies' },
    { uri: '/triggers', label: 'Triggered messages', managersOnly: true },
    { uri: '/reports', label: 'Reports', managersOnly: true },
    { uri: '/reports/team', label: 'Team performance', nested: true, managersOnly: true },
    { uri: '/integrations', label: 'Integrations', managersOnly: true },
    { uri: '/webhooks', label: 'Webhooks', nested: true, managersOnly: true },
    { uri: '/members', label: 'People', managersOnly: true },
    { uri: '/teams', label: 'Teams', nested: true, managersOnly: true },
    { uri: '/chat-notifications/edit', label: 'My notifications' },
    { uri: '/company-settings/edit', label: 'Settings', managersOnly: true },
    { uri: '/whatsapp-account/edit', label: 'WhatsApp', ownersOnly: true },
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
    const { company, path } = useCompany();
    const { auth, companies, name, whatsappConnected, unreadConversations } = page.props;
    const current = page.url.split('?')[0];

    function isActive(uri: string) {
        return current === path(uri) || (uri !== '' && current.startsWith(`${path(uri)}/`));
    }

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

                <div className="px-5 pb-4">
                    {companies.length > 1 ? (
                        <select
                            aria-label="Company"
                            value={company.slug}
                            onChange={(event) => router.visit(`/${event.target.value}`)}
                            className="w-full rounded-lg border border-slate-700 bg-slate-800 px-2 py-1.5 text-sm text-white"
                        >
                            {companies.map((item) => (
                                <option key={item.slug} value={item.slug}>
                                    {item.name}
                                </option>
                            ))}
                        </select>
                    ) : (
                        <p className="truncate text-sm text-slate-400">{company.name}</p>
                    )}
                </div>

                {auth.is_super_admin && (
                    <Link href="/admin" className="mx-5 mb-4 text-sm font-medium text-emerald-400 hover:underline">
                        All companies
                    </Link>
                )}

                <nav className="flex gap-1 overflow-x-auto px-3 lg:flex-col">
                    {navigation
                        .filter((item) => company.can_manage || !item.managersOnly)
                        .filter((item) => company.is_owner || !item.ownersOnly)
                        .map((item) => (
                            <Link
                                key={item.uri}
                                href={path(item.uri)}
                                prefetch
                                className={`flex items-center justify-between gap-2 rounded-lg px-3 py-2 text-sm font-medium whitespace-nowrap ${item.nested ? 'lg:ml-4 lg:py-1.5' : ''} ${isActive(item.uri) ? 'bg-slate-800 text-white' : 'hover:bg-slate-800/60 hover:text-white'}`}
                            >
                                {item.label}
                                {item.uri === '/conversations' && unreadConversations > 0 && (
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
                {!whatsappConnected && (
                    <div className="border-b border-amber-200 bg-amber-50 px-6 py-2.5 text-sm text-amber-900">
                        WhatsApp isn't connected yet, so messages can't be sent.{' '}
                        {company.is_owner ? (
                            <Link href={path('/whatsapp-account/edit')} className="font-medium underline">
                                Connect WhatsApp
                            </Link>
                        ) : (
                            'Ask an owner of this company to connect it.'
                        )}
                    </div>
                )}

                <div className="mx-auto max-w-6xl space-y-6 px-6 py-8">
                    <header className="flex flex-wrap items-center justify-between gap-4">
                        <h1 className="text-2xl font-semibold tracking-tight">{title}</h1>
                        {actions && <div className="flex items-center gap-2">{actions}</div>}
                    </header>

                    <FlashMessages />

                    {children}
                </div>
            </main>
        </div>
    );
}

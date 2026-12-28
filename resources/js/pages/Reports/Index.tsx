import { Link } from '@inertiajs/react';

import { LinkButton } from '@/components/ui';
import { useCompany } from '@/hooks/useCompany';
import AppLayout from '@/layouts/AppLayout';

interface Props {
    reports: { title: string; description: string; path: string }[];
}

export default function Index({ reports }: Props) {
    const { path } = useCompany();

    return (
        <AppLayout
            title="Reports"
            actions={
                <LinkButton href={path('/reports/prices')} variant="secondary">
                    Message prices
                </LinkButton>
            }
        >
            <ul className="grid gap-4 sm:grid-cols-2 lg:grid-cols-3">
                {reports.map((report) => (
                    <li key={report.path}>
                        <Link
                            href={path(report.path)}
                            className="block h-full rounded-xl border border-slate-200 bg-white p-5 shadow-xs transition hover:border-emerald-500"
                        >
                            <h2 className="font-semibold">{report.title}</h2>
                            <p className="mt-1 text-sm text-slate-600">{report.description}</p>
                        </Link>
                    </li>
                ))}
            </ul>
        </AppLayout>
    );
}

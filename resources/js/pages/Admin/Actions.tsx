import { Card, EmptyState, Pagination } from '@/components/ui';
import AdminLayout from '@/layouts/AdminLayout';
import { formatDate, type Paginator } from '@/types';

interface AdminAction {
    id: number;
    user_name: string;
    company_name: string;
    action: 'suspended' | 'reactivated' | 'limit_changed';
    details: string | null;
    created_at: string;
}

const labels: Record<AdminAction['action'], string> = {
    suspended: 'suspended',
    reactivated: 'reactivated',
    limit_changed: 'changed the limit of',
};

export default function Actions({ actions }: { actions: Paginator<AdminAction> }) {
    return (
        <AdminLayout title="Log">
            <Card>
                {actions.data.length === 0 ? (
                    <EmptyState title="Nothing has been changed yet" />
                ) : (
                    <ul className="divide-y divide-slate-100 text-sm">
                        {actions.data.map((action) => (
                            <li key={action.id} className="flex flex-wrap justify-between gap-4 py-2.5">
                                <span>
                                    <strong className="font-medium">{action.user_name}</strong> {labels[action.action]}{' '}
                                    <strong className="font-medium">{action.company_name}</strong>
                                    {action.details && <span className="text-slate-500"> ({action.details})</span>}
                                </span>
                                <time className="text-slate-500">{formatDate(action.created_at)}</time>
                            </li>
                        ))}
                    </ul>
                )}
            </Card>
            <Pagination paginator={actions} />
        </AdminLayout>
    );
}

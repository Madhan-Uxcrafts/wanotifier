import { Link } from '@inertiajs/react';

import { LocalTable } from '@/components/LocalTable';
import { statusLabels } from '@/components/sequences';
import { Badge, EmptyState, LinkButton } from '@/components/ui';
import { useCompany } from '@/hooks/useCompany';
import AppLayout from '@/layouts/AppLayout';
import { formatDay } from '@/types';
import type { EnrollmentStatus, Sequence } from '@/types/sequences';

interface Props {
    sequences: Sequence[];
    counts: Record<string, Partial<Record<EnrollmentStatus, number>>>;
}

export default function Index({ sequences, counts }: Props) {
    const { company, path } = useCompany();
    const count = (sequence: Sequence, status: EnrollmentStatus) => counts[sequence.id]?.[status] ?? 0;

    return (
        <AppLayout
            title="Sequences"
            actions={company.can_manage && <LinkButton href={path('/sequences/create')}>New sequence</LinkButton>}
        >
            <LocalTable
                rows={sequences}
                searchBy={(sequence) => sequence.name}
                empty={
                    <EmptyState title="No sequences yet">
                        A sequence sends a row of templates over days or weeks to each contact who joins it, for example
                        everyone who gets a certain tag.
                    </EmptyState>
                }
                columns={[
                    {
                        label: 'Name',
                        sortBy: (sequence) => sequence.name,
                        render: (sequence) => (
                            <Link
                                href={path(`/sequences/${sequence.id}`)}
                                className="font-medium text-emerald-700 hover:underline"
                            >
                                {sequence.name}
                            </Link>
                        ),
                    },
                    {
                        label: 'Status',
                        sortBy: (sequence) => Number(sequence.active),
                        render: (sequence) => <Badge status={sequence.active ? 'active' : 'paused'} />,
                    },
                    {
                        label: 'Messages',
                        sortBy: (sequence) => sequence.current_steps_count ?? 0,
                        render: (sequence) => sequence.current_steps_count ?? 0,
                    },
                    ...(['active', 'finished', 'stopped'] as const).map((status) => ({
                        label: statusLabels[status],
                        sortBy: (sequence: Sequence) => count(sequence, status),
                        render: (sequence: Sequence) => count(sequence, status).toLocaleString(),
                    })),
                    {
                        label: 'Created',
                        sortBy: (sequence) => sequence.created_at,
                        render: (sequence) => formatDay(sequence.created_at),
                    },
                ]}
                actions={(sequence) =>
                    company.can_manage && (
                        <Link
                            href={path(`/sequences/${sequence.id}/edit`)}
                            className="text-emerald-700 hover:underline"
                        >
                            Edit
                        </Link>
                    )
                }
            />
        </AppLayout>
    );
}

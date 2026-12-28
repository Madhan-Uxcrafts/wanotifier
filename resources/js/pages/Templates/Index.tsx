import { Link, router } from '@inertiajs/react';

import { Badge, Button, Card, EmptyState, LinkButton } from '@/components/ui';
import { useCompany } from '@/hooks/useCompany';
import AppLayout from '@/layouts/AppLayout';
import { type MessageTemplate, formatDate } from '@/types';

export default function Index({ templates }: { templates: MessageTemplate[] }) {
    const { company, path } = useCompany();
    return (
        <AppLayout
            title="Message templates"
            actions={
                company.can_manage && (
                    <>
                        <Button
                            variant="secondary"
                            onClick={() => router.post(path('/message-templates/sync'), {}, { preserveScroll: true })}
                        >
                            Sync from Meta
                        </Button>
                        <LinkButton href={path('/message-templates/create')}>New template</LinkButton>
                    </>
                )
            }
        >
            <Card>
                {templates.length === 0 ? (
                    <EmptyState title="No templates yet">
                        WhatsApp only lets businesses start conversations with templates that Meta has approved.
                    </EmptyState>
                ) : (
                    <div className="overflow-x-auto">
                        <table className="w-full text-left text-sm">
                            <thead className="border-b border-slate-200 text-xs text-slate-500 uppercase">
                                <tr>
                                    <th className="py-2 pr-4 font-medium">Name</th>
                                    <th className="py-2 pr-4 font-medium">Preview</th>
                                    <th className="py-2 pr-4 font-medium">Category</th>
                                    <th className="py-2 pr-4 font-medium">Status</th>
                                    <th className="py-2 font-medium">Updated</th>
                                </tr>
                            </thead>
                            <tbody className="divide-y divide-slate-100">
                                {templates.map((template) => (
                                    <tr key={template.id}>
                                        <td className="py-2.5 pr-4">
                                            {company.can_manage ? (
                                                <Link
                                                    href={path(`/message-templates/${template.id}/edit`)}
                                                    className="font-medium hover:underline"
                                                >
                                                    {template.name}
                                                </Link>
                                            ) : (
                                                <span className="font-medium">{template.name}</span>
                                            )}
                                            <p className="text-xs text-slate-500">{template.language}</p>
                                        </td>
                                        <td className="max-w-sm truncate py-2.5 pr-4 text-slate-600">
                                            {template.body}
                                        </td>
                                        <td className="py-2.5 pr-4 capitalize">{template.category}</td>
                                        <td className="py-2.5 pr-4">
                                            <Badge status={template.status} />
                                        </td>
                                        <td className="py-2.5 text-slate-500">{formatDate(template.updated_at)}</td>
                                    </tr>
                                ))}
                            </tbody>
                        </table>
                    </div>
                )}
            </Card>
        </AppLayout>
    );
}

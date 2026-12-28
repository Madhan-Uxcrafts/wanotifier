import { router } from '@inertiajs/react';
import { type FormEvent, type ReactNode, useState } from 'react';

import {
    Badge,
    Button,
    Card,
    EmptyState,
    Input,
    LinkButton,
    MessagePreview,
    Pagination,
    Select,
    TagPill,
} from '@/components/ui';
import { useCompany } from '@/hooks/useCompany';
import AppLayout from '@/layouts/AppLayout';
import {
    type Campaign,
    type ContactList,
    type Message,
    type MessageStatus,
    type MessageTemplate,
    type Paginator,
    type SmartSegment,
    type Tag,
    campaignState,
    formatDate,
    formatInTimezone,
    renderBody,
} from '@/types';

type ResultStatus = Exclude<MessageStatus, 'received'>;

interface Props {
    campaign: Campaign;
    template: MessageTemplate;
    lists: ContactList[];
    segments: SmartSegment[];
    included_tags: Tag[];
    excluded_tags: Tag[];
    counts: Record<ResultStatus, number>;
    retrying: number;
    messages: Paginator<Message>;
    filters: { search: string | null; status: ResultStatus | null };
    sends_left: number;
    daily_limit: number;
    timezone: string;
}

const statuses: ResultStatus[] = ['queued', 'sent', 'delivered', 'read', 'failed'];

export default function Show({
    campaign,
    template,
    lists,
    segments,
    included_tags,
    excluded_tags,
    counts,
    retrying,
    messages,
    filters,
    sends_left,
    daily_limit,
    timezone,
}: Props) {
    const { company, path } = useCompany();
    const state = campaignState(campaign);
    const total = statuses.reduce((sum, status) => sum + counts[status], 0);
    const audience = [...lists, ...segments].map((item) => item.name).join(', ');

    const isNarrowed = included_tags.length + excluded_tags.length > 0;

    function launch() {
        if (confirm('Send this broadcast now? Messages can’t be recalled once they go out.')) {
            router.post(path(`/campaigns/${campaign.id}/launch`));
        }
    }

    function cancel() {
        if (confirm('Cancel the schedule? The broadcast stays saved, and you can schedule it again.')) {
            router.delete(path(`/campaigns/${campaign.id}/schedule`));
        }
    }

    function destroy() {
        if (confirm('Delete this broadcast and its delivery report?')) {
            router.delete(path(`/campaigns/${campaign.id}`));
        }
    }

    return (
        <AppLayout
            title={campaign.title}
            actions={
                <>
                    {campaign.launched_at && (
                        <Button
                            variant="secondary"
                            onClick={() => router.reload({ only: ['counts', 'retrying', 'messages'] })}
                        >
                            Refresh
                        </Button>
                    )}
                    {company.can_manage && !campaign.launched_at && (
                        <>
                            <Button onClick={launch}>Send now</Button>
                            <LinkButton href={path(`/campaigns/${campaign.id}/edit`)} variant="secondary">
                                Edit
                            </LinkButton>
                            {campaign.scheduled_at && (
                                <Button variant="secondary" onClick={cancel}>
                                    Cancel schedule
                                </Button>
                            )}
                        </>
                    )}
                    {company.can_manage && (
                        <Button variant="secondary" onClick={destroy}>
                            Delete
                        </Button>
                    )}
                </>
            }
        >
            {campaign.scheduled_at && state === 'scheduled' && (
                <div className="rounded-xl border border-amber-200 bg-amber-50 px-5 py-4 text-sm text-amber-900">
                    <strong>Scheduled for {formatInTimezone(campaign.scheduled_at, timezone)}</strong> ({timezone}). You
                    can change or cancel it until then.
                </div>
            )}
            {campaign.launch_error && (
                <div className="rounded-xl border border-rose-200 bg-rose-50 px-5 py-4 text-sm text-rose-900">
                    <strong>
                        This wasn’t sent
                        {campaign.scheduled_at && ` on ${formatInTimezone(campaign.scheduled_at, timezone)}`}.
                    </strong>{' '}
                    {campaign.launch_error}
                    {company.can_manage && ' Once that’s sorted out, send it now or edit it to choose a new time.'}
                </div>
            )}

            {!campaign.launched_at && (
                <p className="text-sm text-slate-600">
                    {company.name} can send {sends_left.toLocaleString()} more template messages now. Its limit is{' '}
                    {daily_limit.toLocaleString()} in any 24 hours.
                </p>
            )}

            <div className="grid grid-cols-2 gap-4 sm:grid-cols-3 lg:grid-cols-6">
                <Figure label="Recipients" value={total} />
                {statuses.map((status) => (
                    <Figure
                        key={status}
                        label={status}
                        value={counts[status]}
                        note={status === 'failed' && retrying > 0 ? `${retrying} will be tried again` : undefined}
                    />
                ))}
            </div>

            <div className="grid gap-6 lg:grid-cols-3">
                <div className="lg:col-span-2">
                    <Card
                        title="Delivery report"
                        actions={
                            company.can_manage &&
                            total > 0 && (
                                <a
                                    href={path(`/campaigns/${campaign.id}/export${query(filters)}`)}
                                    className="text-sm font-medium text-emerald-700 hover:underline"
                                >
                                    Export CSV
                                </a>
                            )
                        }
                    >
                        {total === 0 ? (
                            <EmptyState title={campaign.launched_at ? 'No messages to show' : 'Not sent yet'}>
                                {!campaign.launched_at &&
                                    `It will go to the subscribed contacts in: ${audience}${isNarrowed ? ', narrowed down by tags' : ''}.`}
                            </EmptyState>
                        ) : (
                            <Results key={query(filters)} campaign={campaign} messages={messages} filters={filters} />
                        )}
                    </Card>
                </div>

                <Card title="Message">
                    <MessagePreview
                        header={template.header_text}
                        body={renderBody(template.body, campaign.body_params)}
                        footer={template.footer}
                        buttons={template.buttons}
                    />
                    <dl className="mt-4 space-y-2 text-sm">
                        <Detail label="Template">{template.name}</Detail>
                        <Detail label="Lists">{audience || '—'}</Detail>
                        {included_tags.length > 0 && (
                            <Detail label="Only with">
                                <Tags tags={included_tags} />
                            </Detail>
                        )}
                        {excluded_tags.length > 0 && (
                            <Detail label="Without">
                                <Tags tags={excluded_tags} />
                            </Detail>
                        )}
                        <Detail label="Retries">
                            {campaign.retry_waits.length > 0
                                ? `After ${campaign.retry_waits.map((hours) => `${hours} h`).join(', then ')}`
                                : 'None'}
                        </Detail>
                        {campaign.summary_after_hours !== null && (
                            <Detail label="Summary email">
                                {campaign.summary_sent_at
                                    ? formatInTimezone(campaign.summary_sent_at, timezone)
                                    : `${campaign.summary_after_hours} h after sending finishes`}
                            </Detail>
                        )}
                        <Detail label="Sent">
                            {campaign.launched_at ? formatInTimezone(campaign.launched_at, timezone) : '—'}
                        </Detail>
                    </dl>
                </Card>
            </div>
        </AppLayout>
    );
}

function query(filters: Props['filters']): string {
    const chosen = Object.entries(filters).filter((entry): entry is [string, string] => Boolean(entry[1]));

    return chosen.length > 0 ? `?${new URLSearchParams(chosen)}` : '';
}

function Results({
    campaign,
    messages,
    filters,
}: {
    campaign: Campaign;
    messages: Paginator<Message>;
    filters: Props['filters'];
}) {
    const { path } = useCompany();
    const [search, setSearch] = useState(filters.search ?? '');

    function filter(changed: Partial<Props['filters']>) {
        router.get(path(`/campaigns/${campaign.id}${query({ ...filters, search, ...changed })}`), undefined, {
            preserveState: true,
            preserveScroll: true,
        });
    }

    function submit(event: FormEvent) {
        event.preventDefault();
        filter({});
    }

    return (
        <div className="space-y-4">
            <form onSubmit={submit} className="flex flex-wrap gap-2">
                <div className="w-56">
                    <Input
                        type="search"
                        aria-label="Search by name or number"
                        placeholder="Name or number"
                        value={search}
                        onChange={(event) => setSearch(event.target.value)}
                    />
                </div>
                <div className="w-40">
                    <Select
                        aria-label="Status"
                        value={filters.status ?? ''}
                        onChange={(event) => filter({ status: (event.target.value || null) as ResultStatus | null })}
                    >
                        <option value="">Every status</option>
                        {statuses.map((status) => (
                            <option key={status} value={status}>
                                {status.charAt(0).toUpperCase() + status.slice(1)}
                            </option>
                        ))}
                    </Select>
                </div>
                <Button type="submit" variant="secondary">
                    Search
                </Button>
            </form>

            {messages.data.length === 0 ? (
                <EmptyState title="Nobody matches these filters" />
            ) : (
                <div className="overflow-x-auto">
                    <table className="w-full text-left text-sm">
                        <thead className="border-b border-slate-200 text-xs text-slate-500 uppercase">
                            <tr>
                                <th className="py-2 pr-4 font-medium">Contact</th>
                                <th className="py-2 pr-4 font-medium">Status</th>
                                <th className="py-2 pr-4 font-medium">Attempts</th>
                                <th className="py-2 font-medium">Queued</th>
                            </tr>
                        </thead>
                        <tbody className="divide-y divide-slate-100">
                            {messages.data.map((message) => (
                                <tr key={message.id} className="align-top">
                                    <td className="py-2.5 pr-4">
                                        <p className="font-medium">{message.contact?.name}</p>
                                        <p className="text-xs text-slate-500">+{message.contact?.phone}</p>
                                    </td>
                                    <td className="py-2.5 pr-4">
                                        <Badge status={message.status} />
                                        {message.error && <p className="mt-1 text-xs text-rose-600">{message.error}</p>}
                                        {message.retry_at && (
                                            <p className="mt-1 text-xs text-slate-500">
                                                Trying again {formatDate(message.retry_at)}
                                            </p>
                                        )}
                                    </td>
                                    <td className="py-2.5 pr-4 tabular-nums">
                                        {message.past_failures.length === 0 ? (
                                            message.attempts
                                        ) : (
                                            <details>
                                                <summary className="cursor-pointer">{message.attempts}</summary>
                                                <ul className="mt-1 space-y-1 text-xs text-slate-500">
                                                    {message.past_failures.map((failure, index) => (
                                                        <li key={index}>
                                                            {formatDate(failure.failed_at)}: {failure.error}
                                                        </li>
                                                    ))}
                                                </ul>
                                            </details>
                                        )}
                                    </td>
                                    <td className="py-2.5 whitespace-nowrap text-slate-500">
                                        {formatDate(message.created_at)}
                                    </td>
                                </tr>
                            ))}
                        </tbody>
                    </table>
                </div>
            )}

            <div className="flex flex-wrap items-center justify-between gap-3 text-sm text-slate-500">
                <span>
                    {messages.from ?? 0} to {messages.to ?? 0} of {messages.total.toLocaleString()}
                </span>
                <Pagination paginator={messages} />
            </div>
        </div>
    );
}

function Figure({ label, value, note }: { label: string; value: number; note?: string }) {
    return (
        <div className="rounded-xl border border-slate-200 bg-white p-4 shadow-xs">
            <p className="text-xs text-slate-500 capitalize">{label}</p>
            <p className="mt-1 text-xl font-semibold tabular-nums">{value.toLocaleString()}</p>
            {note && <p className="mt-1 text-xs text-slate-500">{note}</p>}
        </div>
    );
}

function Detail({ label, children }: { label: string; children: ReactNode }) {
    return (
        <div className="flex justify-between gap-4">
            <dt className="text-slate-500">{label}</dt>
            <dd className="text-right">{children}</dd>
        </div>
    );
}

function Tags({ tags }: { tags: Tag[] }) {
    return (
        <span className="flex flex-wrap justify-end gap-1">
            {tags.map((tag) => (
                <TagPill key={tag.id} tag={tag} />
            ))}
        </span>
    );
}

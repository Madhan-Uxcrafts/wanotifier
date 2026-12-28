import { Link, useForm, useHttp } from '@inertiajs/react';
import { type FormEvent, type ReactNode, useEffect, useState } from 'react';

import { useMediaFiles } from '@/components/media';
import { BodyVariables, HeaderAndButtonValues, TemplatePreview, startingValues } from '@/components/templates';
import { Button, Card, EmptyState, Field, Input, LinkButton, MessagePreview, Select, TagPill } from '@/components/ui';
import { useCompany } from '@/hooks/useCompany';
import AppLayout from '@/layouts/AppLayout';
import {
    type Campaign,
    type ContactList,
    type MessageTemplate,
    type SmartSegment,
    type Tag,
    variableCount,
} from '@/types';
import type { MediaFile } from '@/types/messages';

interface Audience {
    contact_list_ids: number[];
    smart_segment_ids: number[];
    included_tag_ids: number[];
    excluded_tag_ids: number[];
}

interface Props {
    campaign: Campaign | null;
    saved: (Audience & { scheduled_for: string | null }) | null;
    templates: MessageTemplate[];
    lists: ContactList[];
    segments: SmartSegment[];
    tags: Tag[];
    attribute_names: string[];
    media: MediaFile[];
    timezone: string;
}

const resultTags = [
    { field: 'sent_tag_id', label: 'Sent' },
    { field: 'delivered_tag_id', label: 'Delivered' },
    { field: 'read_tag_id', label: 'Read' },
    { field: 'failed_tag_id', label: 'Failed' },
] as const;

export default function Form({
    campaign,
    saved,
    templates,
    lists,
    segments,
    tags,
    attribute_names,
    media,
    timezone,
}: Props) {
    const { path } = useCompany();
    const { files, remember } = useMediaFiles(media);
    const { data, setData, post, put, processing, errors, transform } = useForm({
        title: campaign?.title ?? '',
        message_template_id: campaign ? String(campaign.message_template_id) : '',
        header_media_id: campaign?.header_media_id ?? null,
        body_params: campaign?.body_params ?? [],
        button_params: campaign?.button_params ?? [],
        contact_list_ids: saved?.contact_list_ids ?? [],
        smart_segment_ids: saved?.smart_segment_ids ?? [],
        included_tag_ids: saved?.included_tag_ids ?? [],
        excluded_tag_ids: saved?.excluded_tag_ids ?? [],
        scheduled_for: saved?.scheduled_for ?? '',
        retry_waits: campaign?.retry_waits ?? [],
        sent_tag_id: campaign?.sent_tag_id ?? null,
        delivered_tag_id: campaign?.delivered_tag_id ?? null,
        read_tag_id: campaign?.read_tag_id ?? null,
        failed_tag_id: campaign?.failed_tag_id ?? null,
        unsubscribe_unreachable: campaign?.unsubscribe_unreachable ?? false,
        summary_after_hours: campaign?.summary_after_hours ?? null,
    });
    const [scheduling, setScheduling] = useState(Boolean(saved?.scheduled_for));
    const fieldErrors = errors as Record<string, string | undefined>;
    const template = templates.find((item) => String(item.id) === data.message_template_id);
    const title = campaign ? 'Edit broadcast' : 'New broadcast';

    function chooseTemplate(id: string) {
        const chosen = templates.find((item) => String(item.id) === id);
        const count = chosen ? variableCount(chosen.body) : 0;

        setData((current) => ({
            ...current,
            ...startingValues(chosen),
            message_template_id: id,
            body_params: Array.from({ length: count }, (_, index) => current.body_params[index] ?? ''),
        }));
    }

    function toggle(field: keyof Audience, id: number) {
        setData(field, data[field].includes(id) ? data[field].filter((item) => item !== id) : [...data[field], id]);
    }

    function submit(event: FormEvent) {
        event.preventDefault();
        transform((current) => ({ ...current, scheduled_for: scheduling ? current.scheduled_for : null }));

        if (campaign) {
            put(path(`/campaigns/${campaign.id}`));
        } else {
            post(path('/campaigns'));
        }
    }

    if (templates.length === 0) {
        return (
            <AppLayout title={title}>
                <Card>
                    <EmptyState title="No approved templates">
                        <p>Broadcasts can only use templates that Meta has approved.</p>
                        <div className="mt-4">
                            <LinkButton href={path('/message-templates/create')}>Create a template</LinkButton>
                        </div>
                    </EmptyState>
                </Card>
            </AppLayout>
        );
    }

    return (
        <AppLayout title={title}>
            <div className="grid gap-6 lg:grid-cols-3">
                <form onSubmit={submit} className="space-y-6 lg:col-span-2">
                    <Card title="Message">
                        <div className="space-y-5">
                            <Field label="Title" error={errors.title} hint="Only your team sees this.">
                                <Input value={data.title} onChange={(event) => setData('title', event.target.value)} />
                            </Field>

                            <Field label="Template" error={errors.message_template_id}>
                                <Select
                                    value={template ? data.message_template_id : ''}
                                    onChange={(event) => chooseTemplate(event.target.value)}
                                >
                                    <option value="">Choose an approved template</option>
                                    {templates.map((item) => (
                                        <option key={item.id} value={item.id}>
                                            {item.name} ({item.language})
                                        </option>
                                    ))}
                                </Select>
                            </Field>

                            {template && data.body_params.length > 0 && (
                                <div className="space-y-4">
                                    <p className="text-sm text-slate-600">
                                        Write the same words for everyone, or insert each contact’s own details. If a
                                        variable ends up empty for someone, their message isn’t sent, so say what to
                                        write instead.
                                    </p>
                                    <BodyVariables
                                        attributes={attribute_names}
                                        values={data}
                                        errors={fieldErrors}
                                        onChange={(changes) => setData((current) => ({ ...current, ...changes }))}
                                    />
                                </div>
                            )}
                            {template && (
                                <HeaderAndButtonValues
                                    template={template}
                                    values={data}
                                    errors={fieldErrors}
                                    files={files}
                                    onUpload={remember}
                                    onChange={(changes) => setData((current) => ({ ...current, ...changes }))}
                                />
                            )}
                        </div>
                    </Card>

                    <Card title="Who gets it">
                        <div className="space-y-5">
                            <Choices legend="Lists" error={errors.contact_list_ids}>
                                {lists.map((list) => (
                                    <Choice
                                        key={list.id}
                                        checked={data.contact_list_ids.includes(list.id)}
                                        onChange={() => toggle('contact_list_ids', list.id)}
                                    >
                                        {list.name} <span className="text-slate-400">({list.contacts_count ?? 0})</span>
                                    </Choice>
                                ))}
                            </Choices>

                            {segments.length > 0 && (
                                <Choices legend="Smart segments" error={errors.smart_segment_ids}>
                                    {segments.map((segment) => (
                                        <Choice
                                            key={segment.id}
                                            checked={data.smart_segment_ids.includes(segment.id)}
                                            onChange={() => toggle('smart_segment_ids', segment.id)}
                                        >
                                            {segment.name}
                                        </Choice>
                                    ))}
                                </Choices>
                            )}

                            {tags.length > 0 && (
                                <>
                                    <Choices
                                        legend="Only contacts with any of these tags"
                                        hint="Choose none to include everyone in the lists and segments."
                                        error={errors.included_tag_ids}
                                    >
                                        {tags.map((tag) => (
                                            <Choice
                                                key={tag.id}
                                                checked={data.included_tag_ids.includes(tag.id)}
                                                onChange={() => toggle('included_tag_ids', tag.id)}
                                            >
                                                <TagPill tag={tag} />
                                            </Choice>
                                        ))}
                                    </Choices>
                                    <Choices
                                        legend="Leave out contacts with any of these tags"
                                        error={errors.excluded_tag_ids}
                                    >
                                        {tags.map((tag) => (
                                            <Choice
                                                key={tag.id}
                                                checked={data.excluded_tag_ids.includes(tag.id)}
                                                onChange={() => toggle('excluded_tag_ids', tag.id)}
                                            >
                                                <TagPill tag={tag} />
                                            </Choice>
                                        ))}
                                    </Choices>
                                </>
                            )}

                            <AudienceCount
                                audience={{
                                    contact_list_ids: data.contact_list_ids,
                                    smart_segment_ids: data.smart_segment_ids,
                                    included_tag_ids: data.included_tag_ids,
                                    excluded_tag_ids: data.excluded_tag_ids,
                                }}
                            />
                        </div>
                    </Card>

                    <Card title="When to send">
                        <div className="space-y-4 text-sm">
                            <label className="flex items-center gap-2">
                                <input
                                    type="radio"
                                    name="when"
                                    checked={!scheduling}
                                    onChange={() => setScheduling(false)}
                                />
                                Save it, and I’ll press Send after checking it
                            </label>
                            <label className="flex items-center gap-2">
                                <input
                                    type="radio"
                                    name="when"
                                    checked={scheduling}
                                    onChange={() => setScheduling(true)}
                                />
                                Send it by itself at a date and time
                            </label>
                            {scheduling && (
                                <div className="max-w-xs">
                                    <Field
                                        label="Date and time"
                                        error={errors.scheduled_for}
                                        hint={`In ${timezone} time.`}
                                    >
                                        <Input
                                            type="datetime-local"
                                            required
                                            value={data.scheduled_for}
                                            onChange={(event) => setData('scheduled_for', event.target.value)}
                                        />
                                    </Field>
                                    <Link
                                        href={path('/company-settings/edit')}
                                        className="mt-1 inline-block text-xs text-emerald-700 hover:underline"
                                    >
                                        Change your company’s timezone
                                    </Link>
                                </div>
                            )}
                        </div>
                    </Card>

                    <Card title="After sending">
                        <div className="space-y-6">
                            <Retries
                                waits={data.retry_waits}
                                errors={fieldErrors}
                                onChange={(waits) => setData('retry_waits', waits)}
                            />

                            {tags.length > 0 && (
                                <fieldset className="space-y-2">
                                    <legend className="text-sm font-medium text-slate-700">
                                        Tag contacts by result
                                    </legend>
                                    <div className="grid gap-3 sm:grid-cols-2">
                                        {resultTags.map(({ field, label }) => (
                                            <Field key={field} label={label} error={errors[field]}>
                                                <Select
                                                    value={data[field] ?? ''}
                                                    onChange={(event) =>
                                                        setData(field, Number(event.target.value) || null)
                                                    }
                                                >
                                                    <option value="">No tag</option>
                                                    {tags.map((tag) => (
                                                        <option key={tag.id} value={tag.id}>
                                                            {tag.name}
                                                        </option>
                                                    ))}
                                                </Select>
                                            </Field>
                                        ))}
                                    </div>
                                    <p className="text-xs text-slate-500">
                                        Someone who read the message also gets the tags for sent and delivered. The
                                        failed tag comes after the last retry.
                                    </p>
                                </fieldset>
                            )}

                            <label className="flex items-start gap-2 text-sm">
                                <input
                                    type="checkbox"
                                    className="mt-1"
                                    checked={data.unsubscribe_unreachable}
                                    onChange={(event) => setData('unsubscribe_unreachable', event.target.checked)}
                                />
                                <span>
                                    Unsubscribe contacts who can’t be reached
                                    <span className="block text-xs text-slate-500">
                                        Only when WhatsApp says the number can’t get messages, or the person turned off
                                        marketing from you.
                                    </span>
                                </span>
                            </label>

                            <div className="space-y-3">
                                <label className="flex items-center gap-2 text-sm">
                                    <input
                                        type="checkbox"
                                        checked={data.summary_after_hours !== null}
                                        onChange={(event) =>
                                            setData('summary_after_hours', event.target.checked ? 24 : null)
                                        }
                                    />
                                    Email me a summary
                                </label>
                                {data.summary_after_hours !== null && (
                                    <div className="max-w-xs">
                                        <Field
                                            label="Hours after sending finishes"
                                            error={errors.summary_after_hours}
                                            hint="Retries count as sending. It goes to whoever sends or schedules the broadcast."
                                        >
                                            <HoursInput
                                                value={data.summary_after_hours}
                                                onChange={(hours) => setData('summary_after_hours', hours)}
                                            />
                                        </Field>
                                    </div>
                                )}
                            </div>
                        </div>
                    </Card>

                    <Button type="submit" disabled={processing}>
                        {scheduling ? 'Schedule broadcast' : 'Save broadcast'}
                    </Button>
                </form>

                <div className="lg:sticky lg:top-6 lg:self-start">
                    <Card title="Preview">
                        {template ? (
                            <TemplatePreview template={template} values={data} files={files} />
                        ) : (
                            <MessagePreview body="" />
                        )}
                    </Card>
                </div>
            </div>
        </AppLayout>
    );
}

function Choices({
    legend,
    hint,
    error,
    children,
}: {
    legend: string;
    hint?: string;
    error?: string;
    children: ReactNode;
}) {
    return (
        <fieldset className="space-y-2">
            <legend className="text-sm font-medium text-slate-700">{legend}</legend>
            <div className="flex flex-wrap gap-2">{children}</div>
            {hint && <p className="text-xs text-slate-500">{hint}</p>}
            {error && <p className="text-xs text-rose-600">{error}</p>}
        </fieldset>
    );
}

function Choice({ checked, onChange, children }: { checked: boolean; onChange: () => void; children: ReactNode }) {
    return (
        <label className="flex items-center gap-2 rounded-lg border border-slate-200 px-3 py-1.5 text-sm">
            <input type="checkbox" checked={checked} onChange={onChange} />
            {children}
        </label>
    );
}

function HoursInput({ value, onChange }: { value: number; onChange: (value: number) => void }) {
    return (
        <Input
            type="number"
            min={1}
            max={168}
            required
            value={value || ''}
            onChange={(event) => onChange(Number(event.target.value))}
        />
    );
}

function Retries({
    waits,
    errors,
    onChange,
}: {
    waits: number[];
    errors: Record<string, string | undefined>;
    onChange: (waits: number[]) => void;
}) {
    return (
        <fieldset className="space-y-3">
            <legend className="text-sm font-medium text-slate-700">Try failed messages again</legend>
            <p className="text-xs text-slate-500">
                Only for failures that may pass, such as WhatsApp being busy or someone getting too much marketing that
                day. Each retry counts toward your sending limit.
            </p>
            {waits.map((wait, index) => (
                <div key={index} className="flex items-end gap-2">
                    <div className="w-64">
                        <Field
                            label={`Retry ${index + 1}: hours after the last failure`}
                            error={errors[`retry_waits.${index}`]}
                        >
                            <HoursInput
                                value={wait}
                                onChange={(hours) =>
                                    onChange(waits.map((item, position) => (position === index ? hours : item)))
                                }
                            />
                        </Field>
                    </div>
                    <Button
                        type="button"
                        variant="secondary"
                        aria-label={`Remove retry ${index + 1}`}
                        onClick={() => onChange(waits.filter((_, position) => position !== index))}
                    >
                        Remove
                    </Button>
                </div>
            ))}
            {waits.length < 3 && (
                <Button type="button" variant="secondary" onClick={() => onChange([...waits, 24])}>
                    Add a retry
                </Button>
            )}
        </fieldset>
    );
}

function AudienceCount({ audience }: { audience: Audience }) {
    const { path } = useCompany();
    const { transform, post } = useHttp<Audience, { count: number }>(audience);
    const [counted, setCounted] = useState<{ key: string; count: number } | null>(null);
    const key = JSON.stringify(audience);
    const isEmpty = audience.contact_list_ids.length === 0 && audience.smart_segment_ids.length === 0;

    useEffect(() => {
        if (isEmpty) {
            return;
        }

        let stale = false;
        const timer = setTimeout(() => {
            transform(() => JSON.parse(key));
            post(path('/campaigns/audience'))
                .then(({ count }) => !stale && setCounted({ key, count }))
                .catch(() => {});
        }, 300);

        return () => {
            stale = true;
            clearTimeout(timer);
        };
    }, [key]);

    return (
        <p aria-live="polite" className="rounded-lg bg-slate-50 px-3 py-2 text-sm text-slate-700">
            {isEmpty ? (
                'Choose a list or segment to see how many contacts it reaches.'
            ) : counted?.key === key ? (
                <>
                    Reaches <strong>{counted.count.toLocaleString()}</strong>{' '}
                    {counted.count === 1 ? 'contact' : 'contacts'} right now, without duplicates or anyone who
                    unsubscribed. They are looked up again when it is sent.
                </>
            ) : (
                'Counting…'
            )}
        </p>
    );
}

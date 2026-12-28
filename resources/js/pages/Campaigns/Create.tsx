import { useForm } from '@inertiajs/react';
import type { FormEvent } from 'react';

import { useMediaFiles } from '@/components/media';
import { HeaderAndButtonValues, TemplatePreview, startingValues } from '@/components/templates';
import { Button, Card, EmptyState, Field, Input, LinkButton, MessagePreview, Select } from '@/components/ui';
import { useCompany } from '@/hooks/useCompany';
import AppLayout from '@/layouts/AppLayout';
import { type ContactList, type MessageTemplate, type SmartSegment, variableCount } from '@/types';

interface Props {
    templates: MessageTemplate[];
    lists: ContactList[];
    segments: SmartSegment[];
}

export default function Create({ templates, lists, segments }: Props) {
    const { path } = useCompany();
    const { files, remember } = useMediaFiles([]);
    const { data, setData, post, processing, errors } = useForm({
        title: '',
        message_template_id: '',
        ...startingValues(undefined),
        contact_list_ids: [] as number[],
        smart_segment_ids: [] as number[],
    });
    const fieldErrors = errors as Record<string, string | undefined>;
    const template = templates.find((item) => String(item.id) === data.message_template_id);
    const variables = template ? variableCount(template.body) : 0;
    const recipients = lists
        .filter((list) => data.contact_list_ids.includes(list.id))
        .reduce((sum, list) => sum + (list.contacts_count ?? 0), 0);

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

    function setParam(index: number, value: string) {
        setData(
            'body_params',
            data.body_params.map((item, position) => (position === index ? value : item)),
        );
    }

    function toggleList(id: number) {
        setData(
            'contact_list_ids',
            data.contact_list_ids.includes(id)
                ? data.contact_list_ids.filter((item) => item !== id)
                : [...data.contact_list_ids, id],
        );
    }

    function toggleSegment(id: number) {
        setData(
            'smart_segment_ids',
            data.smart_segment_ids.includes(id)
                ? data.smart_segment_ids.filter((item) => item !== id)
                : [...data.smart_segment_ids, id],
        );
    }

    function submit(event: FormEvent) {
        event.preventDefault();
        post(path('/campaigns'));
    }

    if (templates.length === 0) {
        return (
            <AppLayout title="New broadcast">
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
        <AppLayout title="New broadcast">
            <div className="grid gap-6 lg:grid-cols-3">
                <form onSubmit={submit} className="space-y-6 lg:col-span-2">
                    <Card>
                        <div className="space-y-5">
                            <Field label="Title" error={errors.title} hint="Only your team sees this.">
                                <Input value={data.title} onChange={(event) => setData('title', event.target.value)} />
                            </Field>

                            <Field label="Template" error={errors.message_template_id}>
                                <Select
                                    value={data.message_template_id}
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

                            {variables > 0 && (
                                <div className="space-y-3">
                                    <p className="text-sm text-slate-600">
                                        Fill the template's variables. Type <code>{'{name}'}</code> or{' '}
                                        <code>{'{phone}'}</code> to use each contact's own details.
                                    </p>
                                    {data.body_params.map((value, index) => (
                                        <Field
                                            key={index}
                                            label={`Variable {{${index + 1}}}`}
                                            error={fieldErrors[`body_params.${index}`]}
                                        >
                                            <Input
                                                value={value}
                                                onChange={(event) => setParam(index, event.target.value)}
                                            />
                                        </Field>
                                    ))}
                                    {errors.body_params && (
                                        <p className="text-xs text-rose-600">{errors.body_params}</p>
                                    )}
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

                            <fieldset className="space-y-2">
                                <legend className="text-sm font-medium text-slate-700">Send to lists</legend>
                                <div className="flex flex-wrap gap-2">
                                    {lists.map((list) => (
                                        <label
                                            key={list.id}
                                            className="flex items-center gap-2 rounded-lg border border-slate-200 px-3 py-1.5 text-sm"
                                        >
                                            <input
                                                type="checkbox"
                                                checked={data.contact_list_ids.includes(list.id)}
                                                onChange={() => toggleList(list.id)}
                                            />
                                            {list.name}{' '}
                                            <span className="text-slate-400">({list.contacts_count ?? 0})</span>
                                        </label>
                                    ))}
                                </div>
                                {errors.contact_list_ids && (
                                    <p className="text-xs text-rose-600">{errors.contact_list_ids}</p>
                                )}
                                <p className="text-xs text-slate-500">
                                    Up to {recipients.toLocaleString()} contacts from lists. Unsubscribed contacts and
                                    duplicates are skipped.
                                </p>
                            </fieldset>

                            {segments.length > 0 && (
                                <fieldset className="space-y-2">
                                    <legend className="text-sm font-medium text-slate-700">
                                        Send to smart segments
                                    </legend>
                                    <div className="flex flex-wrap gap-2">
                                        {segments.map((segment) => (
                                            <label
                                                key={segment.id}
                                                className="flex items-center gap-2 rounded-lg border border-slate-200 px-3 py-1.5 text-sm"
                                            >
                                                <input
                                                    type="checkbox"
                                                    checked={data.smart_segment_ids.includes(segment.id)}
                                                    onChange={() => toggleSegment(segment.id)}
                                                />
                                                {segment.name}
                                            </label>
                                        ))}
                                    </div>
                                    <p className="text-xs text-slate-500">
                                        A segment's contacts are looked up when the broadcast is sent.
                                    </p>
                                </fieldset>
                            )}

                            <Button type="submit" disabled={processing}>
                                Save broadcast
                            </Button>
                        </div>
                    </Card>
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

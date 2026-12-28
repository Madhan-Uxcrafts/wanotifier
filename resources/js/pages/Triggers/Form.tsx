import { useForm } from '@inertiajs/react';
import type { FormEvent } from 'react';

import { prettyJson } from '@/components/code';
import { TemplatePreview } from '@/components/templates';
import { Button, Card, EmptyState, Field, Input, LinkButton, MessagePreview, Select, Textarea } from '@/components/ui';
import { useCompany } from '@/hooks/useCompany';
import AppLayout from '@/layouts/AppLayout';
import { asText, listFields, parseRequest, sampleRecipient, valueAt, valueFields } from '@/requestFields';
import {
    type ContactList,
    type MessageTemplate,
    type Trigger,
    type TriggerAudience,
    type TriggerMapping,
    variableCount,
} from '@/types';

interface Props {
    trigger: Trigger | null;
    templates: MessageTemplate[];
    lists: ContactList[];
    contact_phone: string | null;
    last_request: string | null;
}

const standardMapping: TriggerMapping = {
    recipients: 'recipients',
    phone: 'phone',
    name: 'name',
    lists: 'lists',
    tags: 'tags',
};

const mappingFields: { name: keyof TriggerMapping; label: string }[] = [
    { name: 'phone', label: 'Phone number' },
    { name: 'name', label: 'Name (optional)' },
    { name: 'lists', label: 'Lists (optional)' },
    { name: 'tags', label: 'Tags (optional)' },
];

export default function Form({ trigger, templates, lists, contact_phone, last_request }: Props) {
    const { path } = useCompany();
    const { data, setData, post, put, processing, errors } = useForm({
        title: trigger?.title ?? '',
        message_template_id: trigger?.message_template_id ? String(trigger.message_template_id) : '',
        active: trigger?.active ?? true,
        delay_minutes: trigger?.delay_minutes ?? 0,
        audience: trigger?.audience ?? ('request' as TriggerAudience),
        contact_phone: contact_phone ?? '',
        contact_list_id: trigger?.contact_list_id ? String(trigger.contact_list_id) : '',
        mapping: trigger?.mapping ?? standardMapping,
        variables: (trigger?.variables ?? []).map(({ path, fallback }) => ({
            path: path ?? '',
            fallback: fallback ?? '',
        })),
        sample: trigger?.sample ? prettyJson(trigger.sample) : '',
    });
    const fieldErrors = errors as Record<string, string | undefined>;
    const template = templates.find((item) => String(item.id) === data.message_template_id);

    const request = parseRequest(data.sample);
    const recipient = data.audience === 'request' ? sampleRecipient(request, data.mapping.recipients) : request;
    const recipientFields = valueFields(recipient);
    const variableFields =
        recipient === request
            ? recipientFields
            : [
                  ...recipientFields,
                  ...valueFields(request).filter(({ path }) => !path.startsWith(`${data.mapping.recipients}.`)),
              ];

    function chooseTemplate(id: string) {
        const chosen = templates.find((item) => String(item.id) === id);
        const count = chosen ? variableCount(chosen.body) : 0;

        setData((current) => ({
            ...current,
            message_template_id: id,
            variables: Array.from(
                { length: count },
                (_, index) => current.variables[index] ?? { path: `variables.${index}`, fallback: '' },
            ),
        }));
    }

    function setMapping(name: keyof TriggerMapping, value: string) {
        setData('mapping', { ...data.mapping, [name]: value });
    }

    function setVariable(index: number, change: Partial<{ path: string; fallback: string }>) {
        setData(
            'variables',
            data.variables.map((item, position) => (position === index ? { ...item, ...change } : item)),
        );
    }

    /** What the template shows for a variable when the sample request comes in. */
    function example({ path, fallback }: { path: string; fallback: string }): string {
        return (path && (asText(valueAt(recipient, path)) || asText(valueAt(request, path)))) || fallback;
    }

    function submit(event: FormEvent) {
        event.preventDefault();
        if (trigger) {
            put(path(`/triggers/${trigger.id}`));
        } else {
            post(path('/triggers'));
        }
    }

    const title = trigger ? 'Edit notification' : 'New notification';

    if (templates.length === 0) {
        return (
            <AppLayout title={title}>
                <Card>
                    <EmptyState title="No approved templates">
                        <p>Notifications can only use templates that WhatsApp has approved.</p>
                        <div className="mt-4">
                            <LinkButton href={path('/message-templates')}>Open templates</LinkButton>
                        </div>
                    </EmptyState>
                </Card>
            </AppLayout>
        );
    }

    return (
        <AppLayout title={title}>
            <form onSubmit={submit} className="grid gap-6 lg:grid-cols-3">
                <datalist id="recipient-fields">
                    {recipientFields.map((field) => (
                        <option key={field.path} value={field.path} label={field.example} />
                    ))}
                </datalist>
                <datalist id="variable-fields">
                    {variableFields.map((field) => (
                        <option key={field.path} value={field.path} label={field.example} />
                    ))}
                </datalist>
                <datalist id="recipient-lists">
                    {listFields(request).map((field) => (
                        <option key={field} value={field} />
                    ))}
                </datalist>

                <div className="space-y-6 lg:col-span-2">
                    <Card title="Message">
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
                            <Field
                                label="Wait before sending, in minutes"
                                error={errors.delay_minutes}
                                hint="0 sends at once. The longest wait is 10,080 minutes, which is a week."
                            >
                                <Input
                                    type="number"
                                    min={0}
                                    max={10080}
                                    value={data.delay_minutes}
                                    onChange={(event) => setData('delay_minutes', Number(event.target.value))}
                                />
                            </Field>
                            <label className="flex items-center gap-2 text-sm text-slate-700">
                                <input
                                    type="checkbox"
                                    checked={data.active}
                                    onChange={(event) => setData('active', event.target.checked)}
                                />
                                Switched on
                            </label>
                        </div>
                    </Card>

                    <Card title="Recipients">
                        <div className="space-y-5">
                            <Field label="Send to" error={errors.audience}>
                                <Select
                                    value={data.audience}
                                    onChange={(event) => setData('audience', event.target.value as TriggerAudience)}
                                >
                                    <option value="request">The people named in the request</option>
                                    <option value="contact">Always the same contact</option>
                                    <option value="list">Always everyone in a list</option>
                                </Select>
                            </Field>
                            {data.audience === 'contact' && (
                                <Field
                                    label="Phone number of the contact"
                                    error={errors.contact_phone}
                                    hint="With the country code. The person must already be in your contacts."
                                >
                                    <Input
                                        value={data.contact_phone}
                                        onChange={(event) => setData('contact_phone', event.target.value)}
                                    />
                                </Field>
                            )}
                            {data.audience === 'list' && (
                                <Field label="List" error={errors.contact_list_id}>
                                    <Select
                                        value={data.contact_list_id}
                                        onChange={(event) => setData('contact_list_id', event.target.value)}
                                    >
                                        <option value="">Choose a list</option>
                                        {lists.map((list) => (
                                            <option key={list.id} value={list.id}>
                                                {list.name} ({list.contacts_count ?? 0})
                                            </option>
                                        ))}
                                    </Select>
                                </Field>
                            )}
                            <p className="text-xs text-slate-500">Unsubscribed contacts never get this message.</p>
                        </div>
                    </Card>

                    <Card
                        title="Request fields"
                        actions={
                            last_request && (
                                <button
                                    type="button"
                                    onClick={() => setData('sample', prettyJson(last_request))}
                                    className="text-sm text-emerald-700 hover:underline"
                                >
                                    Use the latest request
                                </button>
                            )
                        }
                    >
                        <div className="space-y-5">
                            <p className="text-sm text-slate-600">
                                The fields below already match our standard format. If your system sends something else,
                                paste one of its requests here, then pick its fields. A path such as{' '}
                                <code>customer.phone</code> or <code>items.0.name</code> leads to a nested value.
                            </p>
                            <Field label="Sample request (optional)" error={errors.sample}>
                                <Textarea
                                    rows={8}
                                    spellCheck={false}
                                    className="font-mono text-xs"
                                    placeholder='{ "order": { "phone": "+919876543210", "number": 1042 } }'
                                    value={data.sample}
                                    onChange={(event) => setData('sample', event.target.value)}
                                />
                            </Field>

                            {data.audience === 'request' && (
                                <>
                                    <Field
                                        label="List of recipients"
                                        error={fieldErrors['mapping.recipients']}
                                        hint="Leave it empty when each request is about one person."
                                    >
                                        <Input
                                            list="recipient-lists"
                                            value={data.mapping.recipients ?? ''}
                                            onChange={(event) => setMapping('recipients', event.target.value)}
                                        />
                                    </Field>
                                    <div className="grid gap-4 sm:grid-cols-2">
                                        {mappingFields.map(({ name, label }) => (
                                            <Field key={name} label={label} error={fieldErrors[`mapping.${name}`]}>
                                                <Input
                                                    list="recipient-fields"
                                                    value={data.mapping[name] ?? ''}
                                                    onChange={(event) => setMapping(name, event.target.value)}
                                                />
                                            </Field>
                                        ))}
                                    </div>
                                </>
                            )}

                            {data.variables.length > 0 && (
                                <div className="space-y-4 border-t border-slate-200 pt-5">
                                    <p className="text-sm text-slate-600">
                                        The fallback is used when the field is missing or empty. Type{' '}
                                        <code>{'{name}'}</code> or <code>{'{phone}'}</code> for the contact's own
                                        details. Without a value or a fallback, that person is skipped.
                                    </p>
                                    {data.variables.map((variable, index) => (
                                        <div key={index}>
                                            <div className="grid gap-4 sm:grid-cols-2">
                                                <Field
                                                    label={`Field for {{${index + 1}}}`}
                                                    error={fieldErrors[`variables.${index}.path`]}
                                                >
                                                    <Input
                                                        list="variable-fields"
                                                        value={variable.path}
                                                        onChange={(event) =>
                                                            setVariable(index, { path: event.target.value })
                                                        }
                                                    />
                                                </Field>
                                                <Field
                                                    label={`Fallback for {{${index + 1}}}`}
                                                    error={fieldErrors[`variables.${index}.fallback`]}
                                                >
                                                    <Input
                                                        value={variable.fallback}
                                                        onChange={(event) =>
                                                            setVariable(index, { fallback: event.target.value })
                                                        }
                                                    />
                                                </Field>
                                            </div>
                                            {fieldErrors[`variables.${index}`] && (
                                                <p className="mt-1 text-xs text-rose-600">
                                                    {fieldErrors[`variables.${index}`]}
                                                </p>
                                            )}
                                        </div>
                                    ))}
                                </div>
                            )}
                            {fieldErrors.variables && <p className="text-xs text-rose-600">{fieldErrors.variables}</p>}
                        </div>
                    </Card>

                    <div className="flex gap-2">
                        <Button type="submit" disabled={processing}>
                            {trigger ? 'Save changes' : 'Create notification'}
                        </Button>
                        <LinkButton href={path(trigger ? `/triggers/${trigger.id}` : '/triggers')} variant="secondary">
                            Cancel
                        </LinkButton>
                    </div>
                </div>

                <div className="lg:sticky lg:top-6 lg:self-start">
                    <Card title="Preview with your sample">
                        {template ? (
                            <TemplatePreview
                                template={template}
                                values={{ body_params: data.variables.map(example) }}
                            />
                        ) : (
                            <MessagePreview body="" />
                        )}
                    </Card>
                </div>
            </form>
        </AppLayout>
    );
}

import { router, useForm } from '@inertiajs/react';
import type { FormEvent } from 'react';

import { Badge, Button, Card, Field, Input, MessagePreview, Select, Textarea } from '@/components/ui';
import { useCompany } from '@/hooks/useCompany';
import AppLayout from '@/layouts/AppLayout';
import {
    type ButtonKind,
    type MessageTemplate,
    type TemplateButton,
    type TemplateCategory,
    variableCount,
} from '@/types';

const buttonKinds: { kind: ButtonKind; label: string; valueLabel?: string }[] = [
    { kind: 'quick_reply', label: 'Quick reply' },
    { kind: 'url', label: 'Visit website', valueLabel: 'Website URL' },
    { kind: 'phone_number', label: 'Call phone number', valueLabel: 'Phone number with country code' },
];

export default function Form({ template }: { template: MessageTemplate | null }) {
    const { path } = useCompany();
    const editable = !template || template.status === 'draft' || template.status === 'rejected';
    const { data, setData, post, put, processing, errors, isDirty } = useForm({
        name: template?.name ?? '',
        category: template?.category ?? ('marketing' as TemplateCategory),
        language: template?.language ?? 'en_US',
        header_text: template?.header_text ?? '',
        body: template?.body ?? '',
        footer: template?.footer ?? '',
        buttons: template?.buttons ?? ([] as TemplateButton[]),
    });
    const fieldErrors = errors as Record<string, string | undefined>;

    function submit(event: FormEvent) {
        event.preventDefault();
        if (template) {
            put(path(`/message-templates/${template.id}`));
        } else {
            post(path('/message-templates'));
        }
    }

    function updateButton(index: number, changes: Partial<TemplateButton>) {
        setData(
            'buttons',
            data.buttons.map((button, position) => (position === index ? { ...button, ...changes } : button)),
        );
    }

    function addVariable() {
        setData('body', `${data.body}{{${variableCount(data.body) + 1}}}`);
    }

    function submitToMeta() {
        if (template) {
            router.post(path(`/message-templates/${template.id}/submission`));
        }
    }

    function destroy() {
        if (template && confirm(`Delete the template "${template.name}"?`)) {
            router.delete(path(`/message-templates/${template.id}`));
        }
    }

    return (
        <AppLayout
            title={template ? template.name : 'New template'}
            actions={
                template && (
                    <>
                        <Badge status={template.status} />
                        {editable && (
                            <Button
                                onClick={submitToMeta}
                                disabled={isDirty}
                                title={isDirty ? 'Save your changes first' : undefined}
                            >
                                Submit to Meta for approval
                            </Button>
                        )}
                        <Button variant="secondary" onClick={destroy}>
                            Delete
                        </Button>
                    </>
                )
            }
        >
            {template?.status === 'rejected' && template.rejection_reason && (
                <div className="rounded-lg border border-rose-200 bg-rose-50 px-4 py-3 text-sm text-rose-900">
                    Meta rejected this template: {template.rejection_reason}. Edit it and submit again.
                </div>
            )}

            <div className="grid gap-6 lg:grid-cols-3">
                <form onSubmit={submit} className="space-y-6 lg:col-span-2">
                    <fieldset disabled={!editable} className="space-y-6">
                        <Card title="Basics">
                            <div className="grid gap-5 sm:grid-cols-2">
                                <div className="sm:col-span-2">
                                    <Field
                                        label="Template name"
                                        error={errors.name}
                                        hint="Lowercase letters, numbers and underscores only."
                                    >
                                        <Input
                                            value={data.name}
                                            onChange={(event) =>
                                                setData(
                                                    'name',
                                                    event.target.value.toLowerCase().replace(/[^a-z0-9_]/g, '_'),
                                                )
                                            }
                                        />
                                    </Field>
                                </div>
                                <Field label="Category" error={errors.category}>
                                    <Select
                                        value={data.category}
                                        onChange={(event) =>
                                            setData('category', event.target.value as TemplateCategory)
                                        }
                                    >
                                        <option value="marketing">Marketing</option>
                                        <option value="utility">Utility</option>
                                        <option value="authentication">Authentication</option>
                                    </Select>
                                </Field>
                                <Field
                                    label="Language code"
                                    error={errors.language}
                                    hint="For example en_US, en, hi, ta."
                                >
                                    <Input
                                        value={data.language}
                                        onChange={(event) => setData('language', event.target.value)}
                                    />
                                </Field>
                            </div>
                        </Card>

                        <Card title="Content">
                            <div className="space-y-5">
                                <Field label="Header (optional)" error={errors.header_text}>
                                    <Input
                                        maxLength={60}
                                        value={data.header_text}
                                        onChange={(event) => setData('header_text', event.target.value)}
                                    />
                                </Field>
                                <Field
                                    label="Body"
                                    error={errors.body}
                                    hint={
                                        <>
                                            Format with *bold*, _italic_, ~strikethrough~. Use {'{{1}}'}, {'{{2}}'} for
                                            values that change per message. {data.body.length}/1024
                                        </>
                                    }
                                >
                                    <Textarea
                                        rows={6}
                                        maxLength={1024}
                                        value={data.body}
                                        onChange={(event) => setData('body', event.target.value)}
                                    />
                                </Field>
                                <Button type="button" variant="secondary" onClick={addVariable}>
                                    Add variable
                                </Button>
                                <Field label="Footer (optional)" error={errors.footer}>
                                    <Input
                                        maxLength={60}
                                        value={data.footer}
                                        onChange={(event) => setData('footer', event.target.value)}
                                    />
                                </Field>
                            </div>
                        </Card>

                        <Card title="Buttons (optional)">
                            <div className="space-y-4">
                                {data.buttons.map((button, index) => {
                                    const kind = buttonKinds.find((item) => item.kind === button.kind);
                                    const error =
                                        fieldErrors[`buttons.${index}.text`] ?? fieldErrors[`buttons.${index}.value`];

                                    return (
                                        <div
                                            key={index}
                                            className="grid gap-3 rounded-lg border border-slate-200 p-3 sm:grid-cols-[10rem_1fr_1fr_auto]"
                                        >
                                            <Select
                                                value={button.kind}
                                                onChange={(event) =>
                                                    updateButton(index, { kind: event.target.value as ButtonKind })
                                                }
                                            >
                                                {buttonKinds.map((item) => (
                                                    <option key={item.kind} value={item.kind}>
                                                        {item.label}
                                                    </option>
                                                ))}
                                            </Select>
                                            <Input
                                                placeholder="Button text"
                                                maxLength={25}
                                                value={button.text}
                                                onChange={(event) => updateButton(index, { text: event.target.value })}
                                            />
                                            {kind?.valueLabel ? (
                                                <Input
                                                    placeholder={kind.valueLabel}
                                                    value={button.value ?? ''}
                                                    onChange={(event) =>
                                                        updateButton(index, { value: event.target.value })
                                                    }
                                                />
                                            ) : (
                                                <span />
                                            )}
                                            <Button
                                                type="button"
                                                variant="secondary"
                                                onClick={() =>
                                                    setData(
                                                        'buttons',
                                                        data.buttons.filter((_, position) => position !== index),
                                                    )
                                                }
                                            >
                                                Remove
                                            </Button>
                                            {error && <p className="text-xs text-rose-600 sm:col-span-4">{error}</p>}
                                        </div>
                                    );
                                })}
                                {data.buttons.length < 10 && (
                                    <Button
                                        type="button"
                                        variant="secondary"
                                        onClick={() =>
                                            setData('buttons', [
                                                ...data.buttons,
                                                { kind: 'quick_reply', text: '', value: null },
                                            ])
                                        }
                                    >
                                        Add button
                                    </Button>
                                )}
                            </div>
                        </Card>

                        {editable && (
                            <Button type="submit" disabled={processing}>
                                {template ? 'Save changes' : 'Save draft'}
                            </Button>
                        )}
                    </fieldset>
                </form>

                <div className="lg:sticky lg:top-6 lg:self-start">
                    <Card title="Preview">
                        <MessagePreview
                            header={data.header_text}
                            body={data.body}
                            footer={data.footer}
                            buttons={data.buttons}
                        />
                    </Card>
                </div>
            </div>
        </AppLayout>
    );
}

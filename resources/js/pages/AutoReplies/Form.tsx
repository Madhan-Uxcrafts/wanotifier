import { useForm } from '@inertiajs/react';
import { type FormEvent, type KeyboardEvent, useState } from 'react';

import { ContentEditor, ContentPreview } from '@/components/content';
import { useMediaFiles } from '@/components/media';
import { BodyVariables, HeaderAndButtonValues, TemplatePreview, startingValues } from '@/components/templates';
import { Button, Card, Field, Input, LinkButton, Select } from '@/components/ui';
import { useCompany } from '@/hooks/useCompany';
import AppLayout from '@/layouts/AppLayout';
import type { AutoReply, MatchType, MessageTemplate } from '@/types';
import type { MediaFile, MessageContent } from '@/types/messages';

interface Props {
    auto_reply: AutoReply | null;
    templates: MessageTemplate[];
    media: MediaFile[];
    attribute_names: string[];
}

export default function Form({ auto_reply, templates, media, attribute_names }: Props) {
    const { path } = useCompany();
    const { files, remember } = useMediaFiles(media);
    const [answer, setAnswer] = useState<'content' | 'template'>(
        auto_reply && !auto_reply.content ? 'template' : 'content',
    );
    const [keyword, setKeyword] = useState('');
    const { data, setData, transform, post, put, processing, errors } = useForm({
        keywords: auto_reply?.keywords ?? [],
        match_type: auto_reply?.match_type ?? ('contains' as MatchType),
        content: auto_reply?.content ?? ({ type: 'text', body: '' } as MessageContent),
        message_template_id: auto_reply?.message_template_id ?? null,
        ...(auto_reply?.template_values ?? startingValues(undefined)),
        active: auto_reply?.active ?? true,
    });
    const fieldErrors = errors as Record<string, string | undefined>;
    const template = templates.find((item) => item.id === data.message_template_id);
    const keywordError =
        errors.keywords ?? Object.entries(fieldErrors).find(([name]) => name.startsWith('keywords.'))?.[1];

    function withTyped(keywords: string[]) {
        const typed = keyword
            .split(',')
            .map((item) => item.trim())
            .filter((item) => item && !keywords.includes(item));

        return [...keywords, ...typed];
    }

    function addKeyword() {
        setData('keywords', withTyped(data.keywords));
        setKeyword('');
    }

    function onKeyDown(event: KeyboardEvent) {
        if (event.key === 'Enter' || event.key === ',') {
            event.preventDefault();
            addKeyword();
        }
    }

    function chooseTemplate(id: string) {
        const chosen = templates.find((item) => item.id === Number(id));
        setData((current) => ({ ...current, message_template_id: chosen?.id ?? null, ...startingValues(chosen) }));
    }

    function submit(event: FormEvent) {
        event.preventDefault();
        transform((form) => ({
            ...form,
            keywords: withTyped(form.keywords),
            content: answer === 'content' ? form.content : null,
            message_template_id: answer === 'template' ? form.message_template_id : null,
        }));
        if (auto_reply) {
            put(path(`/auto-replies/${auto_reply.id}`));
        } else {
            post(path('/auto-replies'));
        }
    }

    return (
        <AppLayout title={auto_reply ? 'Edit auto-reply' : 'New auto-reply'}>
            <form onSubmit={submit} className="grid gap-6 lg:grid-cols-5">
                <div className="lg:col-span-3">
                    <Card>
                        <div className="space-y-5">
                            <div className="grid gap-4 sm:grid-cols-3">
                                <Field label="When a message" error={errors.match_type}>
                                    <Select
                                        value={data.match_type}
                                        onChange={(event) => setData('match_type', event.target.value as MatchType)}
                                    >
                                        <option value="contains">contains</option>
                                        <option value="exact">is exactly</option>
                                    </Select>
                                </Field>
                                <div className="space-y-2 sm:col-span-2">
                                    <Field
                                        label="Any of these keywords"
                                        error={keywordError}
                                        hint="Press Enter after each one. Upper and lower case are treated the same."
                                    >
                                        <Input
                                            value={keyword}
                                            placeholder={data.keywords.length === 0 ? 'price' : 'Add another'}
                                            maxLength={100}
                                            onChange={(event) => setKeyword(event.target.value)}
                                            onKeyDown={onKeyDown}
                                            onBlur={addKeyword}
                                        />
                                    </Field>
                                    <div className="flex flex-wrap gap-1.5">
                                        {data.keywords.map((item) => (
                                            <span
                                                key={item}
                                                className="inline-flex items-center gap-1 rounded-md bg-slate-100 px-2 py-0.5 text-sm"
                                            >
                                                {item}
                                                <button
                                                    type="button"
                                                    aria-label={`Remove ${item}`}
                                                    onClick={() =>
                                                        setData(
                                                            'keywords',
                                                            data.keywords.filter((known) => known !== item),
                                                        )
                                                    }
                                                    className="text-slate-500 hover:text-rose-600"
                                                >
                                                    ×
                                                </button>
                                            </span>
                                        ))}
                                    </div>
                                </div>
                            </div>

                            <Field label="Answer with">
                                <Select
                                    value={answer}
                                    onChange={(event) => setAnswer(event.target.value as typeof answer)}
                                >
                                    <option value="content">A message</option>
                                    <option value="template">An approved template</option>
                                </Select>
                            </Field>

                            {answer === 'content' ? (
                                <ContentEditor
                                    value={data.content}
                                    onChange={(content) => setData('content', content)}
                                    errors={fieldErrors}
                                    files={files}
                                    onUpload={remember}
                                />
                            ) : (
                                <>
                                    <Field
                                        label="Template"
                                        error={errors.message_template_id ?? errors.content}
                                        hint="Counts towards the company's daily limit for template messages."
                                    >
                                        <Select
                                            value={data.message_template_id ?? ''}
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
                                    {data.body_params.length > 0 && (
                                        <p className="text-sm text-slate-600">
                                            Write the same words for everyone, or insert each contact’s own details. If
                                            a variable ends up empty for someone, they get no answer, so say what to
                                            write instead.
                                        </p>
                                    )}
                                    <BodyVariables
                                        attributes={attribute_names}
                                        values={data}
                                        errors={fieldErrors}
                                        onChange={(changes) => setData((current) => ({ ...current, ...changes }))}
                                    />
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
                                </>
                            )}

                            <label className="flex items-center gap-2 text-sm text-slate-700">
                                <input
                                    type="checkbox"
                                    checked={data.active}
                                    onChange={(event) => setData('active', event.target.checked)}
                                />
                                Active
                            </label>

                            <div className="flex gap-2">
                                <Button type="submit" disabled={processing}>
                                    {auto_reply ? 'Save changes' : 'Create auto-reply'}
                                </Button>
                                <LinkButton href={path('/auto-replies')} variant="secondary">
                                    Cancel
                                </LinkButton>
                            </div>
                        </div>
                    </Card>
                </div>

                <div className="lg:col-span-2">
                    <Card title="Preview">
                        {answer === 'content' ? (
                            <ContentPreview content={data.content} files={files} />
                        ) : template ? (
                            <TemplatePreview template={template} values={data} files={files} />
                        ) : (
                            <p className="text-sm text-slate-500">Choose a template to see it here.</p>
                        )}
                    </Card>
                </div>
            </form>
        </AppLayout>
    );
}

import type { ReactNode } from 'react';

import { MediaUpload, MediaView } from '@/components/media';
import { Button, Field, Input, MessagePreview, Select, Textarea } from '@/components/ui';
import {
    type ContentType,
    type ListSection,
    type MediaFile,
    type MessageContent,
    changeType,
    contentLabels,
} from '@/types/messages';

type Errors = Record<string, string | undefined>;

/** Edits any message content. `errors` are the form's, with names such as `content.buttons.0.title`. */
export function ContentEditor({
    value,
    onChange,
    errors,
    files,
    onUpload,
    textField,
}: {
    value: MessageContent;
    onChange: (value: MessageContent) => void;
    errors: Errors;
    files: MediaFile[];
    onUpload: (file: MediaFile) => void;
    /** Replaces the plain text box, for a page that adds something to it. */
    textField?: ReactNode;
}) {
    return (
        <div className="space-y-4">
            <Field label="Type" error={errors.content}>
                <Select
                    value={value.type}
                    onChange={(event) => onChange(changeType(value, event.target.value as ContentType))}
                >
                    {Object.entries(contentLabels).map(([type, label]) => (
                        <option key={type} value={type}>
                            {label}
                        </option>
                    ))}
                </Select>
            </Field>

            {'media_id' in value && (
                <MediaUpload
                    key={value.type}
                    label={contentLabels[value.type]}
                    kind={value.type}
                    value={value.media_id}
                    files={files}
                    error={errors['content.media_id']}
                    onUpload={(file) => {
                        onUpload(file);
                        onChange({ ...value, media_id: file.id });
                    }}
                />
            )}
            {'caption' in value && (
                <Field label="Caption (optional)" error={errors['content.caption']}>
                    <Textarea
                        rows={2}
                        maxLength={1024}
                        value={value.caption ?? ''}
                        onChange={(event) => onChange({ ...value, caption: event.target.value })}
                    />
                </Field>
            )}

            {'header' in value && (
                <Field label="Header (optional)" error={errors['content.header']}>
                    <Input
                        maxLength={60}
                        value={value.header ?? ''}
                        onChange={(event) => onChange({ ...value, header: event.target.value })}
                    />
                </Field>
            )}
            {'body' in value &&
                (value.type === 'text' && textField ? (
                    textField
                ) : (
                    <Field
                        label="Message"
                        error={errors['content.body']}
                        hint="Supports *bold*, _italic_ and ~strikethrough~."
                    >
                        <Textarea
                            rows={4}
                            maxLength={value.type === 'text' || value.type === 'list' ? 4096 : 1024}
                            value={value.body}
                            onChange={(event) => onChange({ ...value, body: event.target.value })}
                        />
                    </Field>
                ))}
            {'footer' in value && (
                <Field label="Footer (optional)" error={errors['content.footer']}>
                    <Input
                        maxLength={60}
                        value={value.footer ?? ''}
                        onChange={(event) => onChange({ ...value, footer: event.target.value })}
                    />
                </Field>
            )}

            {value.type === 'buttons' && (
                <fieldset className="space-y-2">
                    <legend className="text-sm font-medium text-slate-700">Buttons</legend>
                    {value.buttons.map((button, index) => (
                        <div key={index}>
                            <div className="flex gap-2">
                                <Input
                                    aria-label={`Button ${index + 1}`}
                                    placeholder="Button text"
                                    maxLength={20}
                                    value={button.title}
                                    onChange={(event) =>
                                        onChange({
                                            ...value,
                                            buttons: replaceAt(value.buttons, index, {
                                                ...button,
                                                title: event.target.value,
                                            }),
                                        })
                                    }
                                />
                                {value.buttons.length > 1 && (
                                    <RemoveButton
                                        label={`Remove button ${index + 1}`}
                                        onClick={() => onChange({ ...value, buttons: removeAt(value.buttons, index) })}
                                    />
                                )}
                            </div>
                            <ErrorText text={errors[`content.buttons.${index}.title`]} />
                        </div>
                    ))}
                    <ErrorText text={errors['content.buttons']} />
                    {value.buttons.length < 3 && (
                        <Button
                            type="button"
                            variant="secondary"
                            onClick={() => onChange({ ...value, buttons: [...value.buttons, { id: '', title: '' }] })}
                        >
                            Add button
                        </Button>
                    )}
                </fieldset>
            )}

            {(value.type === 'list' || value.type === 'url_button') && (
                <Field
                    label={value.type === 'list' ? 'Text on the button that opens the list' : 'Button text'}
                    error={errors['content.button']}
                >
                    <Input
                        maxLength={20}
                        value={value.button}
                        onChange={(event) => onChange({ ...value, button: event.target.value })}
                    />
                </Field>
            )}
            {value.type === 'url_button' && (
                <Field label="Website address" error={errors['content.url']}>
                    <Input
                        placeholder="https://"
                        value={value.url}
                        onChange={(event) => onChange({ ...value, url: event.target.value })}
                    />
                </Field>
            )}
            {value.type === 'list' && (
                <SectionsEditor
                    sections={value.sections}
                    errors={errors}
                    onChange={(sections) => onChange({ ...value, sections })}
                />
            )}
        </div>
    );
}

function SectionsEditor({
    sections,
    errors,
    onChange,
}: {
    sections: ListSection[];
    errors: Errors;
    onChange: (sections: ListSection[]) => void;
}) {
    const hasRoom = sections.reduce((sum, section) => sum + section.rows.length, 0) < 10;
    const blankRow = { id: '', title: '', description: null };

    return (
        <fieldset className="space-y-3">
            <legend className="text-sm font-medium text-slate-700">Options (up to 10)</legend>
            {sections.map((section, index) => {
                const name = `content.sections.${index}`;
                const setRows = (rows: ListSection['rows']) =>
                    onChange(replaceAt(sections, index, { ...section, rows }));

                return (
                    <div key={index} className="space-y-2 rounded-lg border border-slate-200 p-3">
                        {sections.length > 1 && (
                            <div className="flex gap-2">
                                <Input
                                    aria-label={`Section ${index + 1} title`}
                                    placeholder="Section title"
                                    maxLength={24}
                                    value={section.title}
                                    onChange={(event) =>
                                        onChange(replaceAt(sections, index, { ...section, title: event.target.value }))
                                    }
                                />
                                <RemoveButton
                                    label={`Remove section ${index + 1}`}
                                    onClick={() => onChange(removeAt(sections, index))}
                                />
                            </div>
                        )}
                        <ErrorText text={errors[`${name}.title`] ?? errors[`${name}.rows`]} />
                        {section.rows.map((row, position) => (
                            <div key={position}>
                                <div className="flex gap-2">
                                    <Input
                                        aria-label={`Option ${position + 1}`}
                                        placeholder="Option"
                                        maxLength={24}
                                        value={row.title}
                                        onChange={(event) =>
                                            setRows(
                                                replaceAt(section.rows, position, {
                                                    ...row,
                                                    title: event.target.value,
                                                }),
                                            )
                                        }
                                    />
                                    <Input
                                        aria-label={`Option ${position + 1} description`}
                                        placeholder="Description (optional)"
                                        maxLength={72}
                                        value={row.description ?? ''}
                                        onChange={(event) =>
                                            setRows(
                                                replaceAt(section.rows, position, {
                                                    ...row,
                                                    description: event.target.value,
                                                }),
                                            )
                                        }
                                    />
                                    {section.rows.length > 1 && (
                                        <RemoveButton
                                            label={`Remove option ${position + 1}`}
                                            onClick={() => setRows(removeAt(section.rows, position))}
                                        />
                                    )}
                                </div>
                                <ErrorText
                                    text={
                                        errors[`${name}.rows.${position}.title`] ??
                                        errors[`${name}.rows.${position}.description`]
                                    }
                                />
                            </div>
                        ))}
                        {hasRoom && (
                            <Button
                                type="button"
                                variant="secondary"
                                onClick={() => setRows([...section.rows, blankRow])}
                            >
                                Add option
                            </Button>
                        )}
                    </div>
                );
            })}
            <ErrorText text={errors['content.sections']} />
            {hasRoom && (
                <Button
                    type="button"
                    variant="secondary"
                    onClick={() => onChange([...sections, { title: '', rows: [blankRow] }])}
                >
                    Add section
                </Button>
            )}
        </fieldset>
    );
}

export function ContentPreview({ content, files }: { content: MessageContent; files: MediaFile[] }) {
    if ('media_id' in content) {
        const file = files.find((item) => item.id === content.media_id);

        return (
            <MessagePreview
                media={
                    content.media_id && file?.kind === content.type ? (
                        <MediaView id={content.media_id} kind={content.type} name={file.name} />
                    ) : (
                        <MediaPlaceholder label={contentLabels[content.type]} />
                    )
                }
                body={('caption' in content && content.caption) || ' '}
            />
        );
    }

    return (
        <MessagePreview
            header={'header' in content ? content.header : null}
            body={content.body}
            footer={'footer' in content ? content.footer : null}
            buttons={contentButtons(content)}
        />
    );
}

/** The texts of the buttons shown below a message. */
export function contentButtons(content: MessageContent): { text: string }[] {
    switch (content.type) {
        case 'buttons':
            return content.buttons.map((button) => ({ text: button.title }));
        case 'list':
            return [{ text: `☰ ${content.button || 'Options'}` }];
        case 'url_button':
            return [{ text: `↗ ${content.button || 'Open'}` }];
        case 'location_request':
            return [{ text: 'Send location' }];
        default:
            return [];
    }
}

export function MediaPlaceholder({ label }: { label: string }) {
    return (
        <div className="flex h-28 items-center justify-center rounded-md bg-slate-100 text-xs text-slate-500">
            {label}
        </div>
    );
}

function RemoveButton({ label, onClick }: { label: string; onClick: () => void }) {
    return (
        <Button type="button" variant="secondary" aria-label={label} onClick={onClick}>
            ×
        </Button>
    );
}

function ErrorText({ text }: { text?: string }) {
    return text ? <p className="mt-1 text-xs text-rose-600">{text}</p> : null;
}

function replaceAt<T>(items: T[], index: number, value: T): T[] {
    return items.map((item, position) => (position === index ? value : item));
}

function removeAt<T>(items: T[], index: number): T[] {
    return items.filter((_, position) => position !== index);
}

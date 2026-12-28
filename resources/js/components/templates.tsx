import { VariableInput } from '@/components/VariableInput';
import { MediaPlaceholder } from '@/components/content';
import { MediaUpload, MediaView } from '@/components/media';
import { Field, Input, MessagePreview } from '@/components/ui';
import { type MessageTemplate, type TemplateButton, renderBody, variableCount } from '@/types';
import { type MediaFile, type TemplateValues, contentLabels } from '@/types/messages';

type Errors = Record<string, string | undefined>;

/** Whether every message has to say what goes in this button. */
export function needsValue(button: TemplateButton): boolean {
    return button.kind === 'copy_code' || (button.kind === 'url' && (button.value ?? '').includes('{{1}}'));
}

/** What a new message starts with: the template's own sample file and code, and blank variables. */
export function startingValues(template: MessageTemplate | undefined): TemplateValues {
    return {
        header_media_id: template?.header_media_id ?? null,
        body_params: Array.from({ length: template ? variableCount(template.body) : 0 }, () => ''),
        button_params: (template?.buttons ?? [])
            .filter(needsValue)
            .map((button) => (button.kind === 'copy_code' ? (button.value ?? '') : '')),
    };
}

/** `attributes` are the names of the custom attributes that a variable can use, besides the contact's own details. */
export function BodyVariables({
    attributes,
    values,
    errors,
    onChange,
}: {
    attributes: string[];
    values: TemplateValues;
    errors: Errors;
    onChange: (changes: Partial<TemplateValues>) => void;
}) {
    return (
        <>
            {values.body_params.map((value, index) => (
                <VariableInput
                    key={index}
                    label={`Variable {{${index + 1}}}`}
                    error={errors[`body_params.${index}`]}
                    attributes={attributes}
                    value={value}
                    onChange={(changed) =>
                        onChange({
                            body_params: values.body_params.map((item, position) =>
                                position === index ? changed : item,
                            ),
                        })
                    }
                />
            ))}
            {errors.body_params && <p className="text-xs text-rose-600">{errors.body_params}</p>}
        </>
    );
}

/** Asks for the header's file and the values of the buttons, if the template has any. */
export function HeaderAndButtonValues({
    template,
    values,
    errors,
    files,
    onUpload,
    onChange,
}: {
    template: MessageTemplate;
    values: Omit<TemplateValues, 'body_params'>;
    errors: Errors;
    files: MediaFile[];
    onUpload: (file: MediaFile) => void;
    onChange: (changes: Partial<Omit<TemplateValues, 'body_params'>>) => void;
}) {
    const kind = template.header_media_kind;

    return (
        <>
            {kind && kind !== 'sticker' && (
                <MediaUpload
                    key={template.id}
                    label={`Header ${contentLabels[kind].toLowerCase()}`}
                    kind={kind}
                    value={values.header_media_id}
                    files={files}
                    error={errors.header_media_id}
                    onUpload={(file) => {
                        onUpload(file);
                        onChange({ header_media_id: file.id });
                    }}
                />
            )}
            {template.buttons.filter(needsValue).map((button, index) => (
                <Field
                    key={index}
                    label={button.kind === 'copy_code' ? 'Code to copy' : `End of the "${button.text}" address`}
                    error={errors[`button_params.${index}`]}
                    hint={button.kind === 'url' ? `Replaces {{1}} in ${button.value}` : undefined}
                >
                    <Input
                        maxLength={button.kind === 'copy_code' ? 20 : 2000}
                        value={values.button_params[index] ?? ''}
                        onChange={(event) =>
                            onChange({
                                button_params: values.button_params.map((item, position) =>
                                    position === index ? event.target.value : item,
                                ),
                            })
                        }
                    />
                </Field>
            ))}
            {errors.button_params && <p className="text-xs text-rose-600">{errors.button_params}</p>}
        </>
    );
}

export function TemplatePreview({
    template,
    values,
    files = [],
}: {
    template: Pick<
        MessageTemplate,
        'header_text' | 'header_media_kind' | 'header_media_id' | 'body' | 'footer' | 'buttons'
    >;
    values?: Partial<TemplateValues>;
    files?: MediaFile[];
}) {
    const kind = template.header_media_kind;
    const fileId = values?.header_media_id ?? template.header_media_id;

    return (
        <MessagePreview
            media={
                kind &&
                (fileId ? (
                    <MediaView id={fileId} kind={kind} name={files.find((file) => file.id === fileId)?.name} />
                ) : (
                    <MediaPlaceholder label={kind === 'sticker' ? 'Sticker' : contentLabels[kind]} />
                ))
            }
            header={kind ? null : template.header_text}
            body={renderBody(template.body, values?.body_params ?? [])}
            footer={template.footer}
            buttons={template.buttons}
        />
    );
}

import { Link, useForm } from '@inertiajs/react';
import { type FormEvent, useState } from 'react';

import { useMediaFiles } from '@/components/media';
import { RuleEditor, blankCondition } from '@/components/sequences';
import { BodyVariables, HeaderAndButtonValues, TemplatePreview, startingValues } from '@/components/templates';
import { Button, Card, EmptyState, Field, Input, LinkButton, Select } from '@/components/ui';
import { useCompany } from '@/hooks/useCompany';
import AppLayout from '@/layouts/AppLayout';
import { type ContactList, type MessageTemplate, type Tag, variableCount } from '@/types';
import type { MediaFile, TemplateValues } from '@/types/messages';
import {
    type Sequence,
    type SequenceRules,
    type SequenceStep,
    type Timing,
    type WaitUnit,
    isComplete,
    weekdays,
} from '@/types/sequences';

interface Props {
    sequence: Sequence | null;
    steps: SequenceStep[];
    templates: MessageTemplate[];
    media: MediaFile[];
    lists: ContactList[];
    tags: Tag[];
    attribute_names: string[];
    timezone: string;
}

interface StepData extends Timing, TemplateValues {
    /** Tells steps apart while they move, as new ones have no ID yet. */
    key: number;
    id: number | null;
    message_template_id: string;
}

type Errors = Record<string, string | undefined>;

const noRules: SequenceRules = { joined_by: 'any', conditions: [] };

function newStep(key: number): StepData {
    return {
        key,
        id: null,
        wait_amount: 1,
        wait_unit: 'days',
        weekdays: [],
        send_from: null,
        send_until: null,
        message_template_id: '',
        header_media_id: null,
        body_params: [],
        button_params: [],
    };
}

export default function Form({ sequence, steps, templates, media, timezone, ...options }: Props) {
    const { path } = useCompany();
    const { files, remember } = useMediaFiles(media);
    const [nextKey, setNextKey] = useState(steps.length + 1);
    const { data, setData, post, put, processing, errors } = useForm({
        name: sequence?.name ?? '',
        start_rules: sequence?.start_rules ?? { ...noRules, conditions: [blankCondition] },
        stop_rules: sequence?.stop_rules ?? noRules,
        stop_on_reply: sequence?.stop_on_reply ?? false,
        can_rejoin: sequence?.can_rejoin ?? false,
        steps:
            steps.length > 0
                ? steps.map(({ template_values, message_template_id, ...step }, key): StepData => ({
                      key,
                      id: step.id,
                      wait_amount: step.wait_amount,
                      wait_unit: step.wait_unit,
                      weekdays: step.weekdays,
                      send_from: step.send_from,
                      send_until: step.send_until,
                      message_template_id: String(message_template_id ?? ''),
                      ...template_values,
                  }))
                : [newStep(0)],
    });
    const fieldErrors = errors as Errors;
    const title = sequence ? 'Edit sequence' : 'New sequence';
    const complete =
        isComplete(data.start_rules) &&
        isComplete(data.stop_rules) &&
        data.steps.every((step) => step.message_template_id !== '');

    function change(key: number, changes: Partial<StepData>) {
        setData((current) => ({
            ...current,
            steps: current.steps.map((step) => (step.key === key ? { ...step, ...changes } : step)),
        }));
    }

    function move(index: number, by: number) {
        const moved = [...data.steps];
        const [step] = moved.splice(index, 1);
        moved.splice(index + by, 0, step);
        setData('steps', moved);
    }

    function submit(event: FormEvent) {
        event.preventDefault();

        if (sequence) {
            put(path(`/sequences/${sequence.id}`));
        } else {
            post(path('/sequences'));
        }
    }

    if (templates.length === 0) {
        return (
            <AppLayout title={title}>
                <Card>
                    <EmptyState title="No approved templates">
                        <p>Sequences can only send templates that WhatsApp has approved.</p>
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
            <form onSubmit={submit} className="space-y-6">
                <Card>
                    <Field label="Name" error={errors.name} hint="Only your team sees this.">
                        <Input
                            required
                            maxLength={100}
                            value={data.name}
                            onChange={(event) => setData('name', event.target.value)}
                        />
                    </Field>
                </Card>

                <Card title="Who joins">
                    <div className="space-y-4">
                        <p className="text-sm text-slate-600">
                            Contacts join at the moment one of these changes. Those who match already don’t, but you can
                            add them yourself once the sequence is on.
                        </p>
                        <RuleEditor
                            name="start_rules"
                            minimum={1}
                            rules={data.start_rules}
                            options={options}
                            errors={fieldErrors}
                            onChange={(rules) => setData('start_rules', rules)}
                        />
                        <Toggle
                            label="Contacts can go through it again"
                            hint="If they meet the rules another time after they finished or left. Nobody is ever in it twice at once."
                            checked={data.can_rejoin}
                            onChange={(checked) => setData('can_rejoin', checked)}
                        />
                    </div>
                </Card>

                <Card title="Who leaves early">
                    <div className="space-y-4">
                        <p className="text-sm text-slate-600">
                            They get no more messages from this sequence. Anyone who unsubscribes always leaves.
                        </p>
                        <Toggle
                            label="Contacts who reply"
                            hint="Any message they send you counts."
                            checked={data.stop_on_reply}
                            onChange={(checked) => setData('stop_on_reply', checked)}
                        />
                        <RuleEditor
                            name="stop_rules"
                            rules={data.stop_rules}
                            options={options}
                            errors={fieldErrors}
                            onChange={(rules) => setData('stop_rules', rules)}
                        />
                    </div>
                </Card>

                {sequence && (
                    <div className="rounded-xl border border-sky-200 bg-sky-50 px-5 py-4 text-sm text-sky-900">
                        <strong>People who are in it now carry on after the last message they got.</strong> Nobody gets
                        the same message twice. Messages that you add or move above that point are skipped for them, and
                        ones that you remove are no longer sent. Someone who finished stays finished.
                    </div>
                )}

                {data.steps.map((step, index) => (
                    <StepCard
                        key={step.key}
                        step={step}
                        index={index}
                        count={data.steps.length}
                        templates={templates}
                        attributes={options.attribute_names}
                        timezone={timezone}
                        files={files}
                        errors={errorsOf(fieldErrors, index)}
                        onUpload={remember}
                        onChange={(changes) => change(step.key, changes)}
                        onMove={(by) => move(index, by)}
                        onRemove={() =>
                            setData(
                                'steps',
                                data.steps.filter((item) => item.key !== step.key),
                            )
                        }
                    />
                ))}
                {errors.steps && <p className="text-xs text-rose-600">{errors.steps}</p>}

                <div className="flex flex-wrap items-center gap-3">
                    <Button
                        type="button"
                        variant="secondary"
                        disabled={data.steps.length >= 50}
                        onClick={() => {
                            setData('steps', [...data.steps, newStep(nextKey)]);
                            setNextKey(nextKey + 1);
                        }}
                    >
                        Add a message
                    </Button>
                    <Button type="submit" disabled={processing || !complete}>
                        Save sequence
                    </Button>
                    {!complete && (
                        <span className="text-sm text-slate-500">
                            Fill in every rule and choose a template for each message.
                        </span>
                    )}
                </div>
            </form>
        </AppLayout>
    );
}

function errorsOf(errors: Errors, index: number): Errors {
    const prefix = `steps.${index}.`;

    return Object.fromEntries(
        Object.entries(errors)
            .filter(([name]) => name.startsWith(prefix))
            .map(([name, error]) => [name.slice(prefix.length), error]),
    );
}

function StepCard({
    step,
    index,
    count,
    templates,
    attributes,
    timezone,
    files,
    errors,
    onUpload,
    onChange,
    onMove,
    onRemove,
}: {
    step: StepData;
    index: number;
    count: number;
    templates: MessageTemplate[];
    attributes: string[];
    timezone: string;
    files: MediaFile[];
    errors: Errors;
    onUpload: (file: MediaFile) => void;
    onChange: (changes: Partial<StepData>) => void;
    onMove: (by: number) => void;
    onRemove: () => void;
}) {
    const { path } = useCompany();
    const template = templates.find((item) => String(item.id) === step.message_template_id);

    function chooseTemplate(id: string) {
        const chosen = templates.find((item) => String(item.id) === id);

        onChange({
            ...startingValues(chosen),
            message_template_id: id,
            body_params: Array.from(
                { length: chosen ? variableCount(chosen.body) : 0 },
                (_, position) => step.body_params[position] ?? '',
            ),
        });
    }

    return (
        <Card
            title={`Message ${index + 1}`}
            actions={
                <span className="flex gap-2">
                    <Button
                        type="button"
                        variant="secondary"
                        aria-label={`Move message ${index + 1} up`}
                        disabled={index === 0}
                        onClick={() => onMove(-1)}
                    >
                        ↑
                    </Button>
                    <Button
                        type="button"
                        variant="secondary"
                        aria-label={`Move message ${index + 1} down`}
                        disabled={index === count - 1}
                        onClick={() => onMove(1)}
                    >
                        ↓
                    </Button>
                    <Button
                        type="button"
                        variant="secondary"
                        aria-label={`Remove message ${index + 1}`}
                        disabled={count === 1}
                        onClick={onRemove}
                    >
                        Remove
                    </Button>
                </span>
            }
        >
            <div className="grid gap-6 lg:grid-cols-3">
                <div className="space-y-5 lg:col-span-2">
                    <div className="grid gap-3 sm:grid-cols-2">
                        <Field
                            label={index === 0 ? 'Wait after joining' : 'Wait after the previous message'}
                            error={errors.wait_amount}
                        >
                            <Input
                                type="number"
                                required
                                min={index === 0 ? 0 : 1}
                                max={999}
                                value={Number.isNaN(step.wait_amount) ? '' : step.wait_amount}
                                onChange={(event) => onChange({ wait_amount: event.target.valueAsNumber })}
                            />
                        </Field>
                        <Field label="Unit" error={errors.wait_unit}>
                            <Select
                                value={step.wait_unit}
                                onChange={(event) => onChange({ wait_unit: event.target.value as WaitUnit })}
                            >
                                <option value="minutes">Minutes</option>
                                <option value="hours">Hours</option>
                                <option value="days">Days</option>
                            </Select>
                        </Field>
                    </div>

                    <fieldset className="space-y-2">
                        <legend className="text-sm font-medium text-slate-700">Only on these days</legend>
                        <div className="flex flex-wrap gap-2">
                            {weekdays.map((name, position) => {
                                const day = position + 1;
                                const chosen = step.weekdays.includes(day);

                                return (
                                    <label
                                        key={day}
                                        className="flex items-center gap-2 rounded-lg border border-slate-200 px-3 py-1.5 text-sm"
                                    >
                                        <input
                                            type="checkbox"
                                            checked={chosen}
                                            onChange={() =>
                                                onChange({
                                                    weekdays: chosen
                                                        ? step.weekdays.filter((item) => item !== day)
                                                        : [...step.weekdays, day],
                                                })
                                            }
                                        />
                                        {name}
                                    </label>
                                );
                            })}
                        </div>
                        <p className="text-xs text-slate-500">Choose none to send on any day.</p>
                        {errors.weekdays && <p className="text-xs text-rose-600">{errors.weekdays}</p>}
                    </fieldset>

                    <div className="grid gap-3 sm:grid-cols-2">
                        <Field label="Not before (optional)" error={errors.send_from}>
                            <Input
                                type="time"
                                value={step.send_from ?? ''}
                                onChange={(event) => onChange({ send_from: event.target.value || null })}
                            />
                        </Field>
                        <Field label="Not after (optional)" error={errors.send_until}>
                            <Input
                                type="time"
                                value={step.send_until ?? ''}
                                onChange={(event) => onChange({ send_until: event.target.value || null })}
                            />
                        </Field>
                    </div>
                    <p className="text-xs text-slate-500">
                        In {timezone} time. A message that is due outside these days and hours waits for the next
                        opening.{' '}
                        <Link href={path('/company-settings/edit')} className="text-emerald-700 hover:underline">
                            Change your company’s timezone
                        </Link>
                    </p>

                    <Field label="Template" error={errors.message_template_id}>
                        <Select
                            value={template ? step.message_template_id : ''}
                            onChange={(event) => chooseTemplate(event.target.value)}
                        >
                            <option value="">Choose an approved template</option>
                            {templates.map((item) => (
                                <option key={item.id} value={item.id}>
                                    {item.name} ({item.language}){item.status !== 'approved' && ' (not approved)'}
                                </option>
                            ))}
                        </Select>
                    </Field>

                    {template && (
                        <>
                            <BodyVariables
                                attributes={attributes}
                                values={step}
                                errors={errors}
                                onChange={(changes) => onChange(changes)}
                            />
                            {step.body_params.length > 0 && (
                                <p className="text-xs text-slate-500">
                                    If a value ends up empty for someone, this message is marked as failed for them and
                                    they move on to the next one. Say what to write instead to avoid that.
                                </p>
                            )}
                            <HeaderAndButtonValues
                                template={template}
                                values={step}
                                errors={errors}
                                files={files}
                                onUpload={onUpload}
                                onChange={(changes) => onChange(changes)}
                            />
                        </>
                    )}
                </div>
                <div>{template && <TemplatePreview template={template} values={step} files={files} />}</div>
            </div>
        </Card>
    );
}

function Toggle({
    label,
    hint,
    checked,
    onChange,
}: {
    label: string;
    hint: string;
    checked: boolean;
    onChange: (checked: boolean) => void;
}) {
    return (
        <label className="flex items-start gap-2 text-sm">
            <input
                type="checkbox"
                className="mt-1"
                checked={checked}
                onChange={(event) => onChange(event.target.checked)}
            />
            <span>
                {label}
                <span className="block text-xs text-slate-500">{hint}</span>
            </span>
        </label>
    );
}

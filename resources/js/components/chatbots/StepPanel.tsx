import { type ReactNode, useId, useState } from 'react';

import { VariableInput } from '@/components/VariableInput';
import { ContentEditor } from '@/components/content';
import { BodyVariables, HeaderAndButtonValues, startingValues } from '@/components/templates';
import { Button, Field, Input, Select, Textarea } from '@/components/ui';
import type { ContactList, MessageTemplate, Tag, User } from '@/types';
import {
    type AnswerKind,
    type Chatbot,
    type Comparison,
    type Field as NamedValue,
    type Flow,
    type FlowTrigger,
    type Issue,
    type Rule,
    type Step,
    type StepAction,
    answerLabels,
    changeAction,
    connect,
    newRule,
    outputs,
    stepName,
    unitOf,
    units,
    withChoiceIds,
} from '@/types/chatbots';
import type { MediaFile } from '@/types/messages';

/** What a step can use, all of it from the bot's own company. */
export interface Options {
    templates: MessageTemplate[];
    tags: Tag[];
    lists: ContactList[];
    users: User[];
    others: Chatbot[];
    attributes: string[];
    files: MediaFile[];
    onUpload: (file: MediaFile) => void;
}

/** `tag` names the field that changed, so that typing in it is one change to undo. */
type Change<T> = (value: T, tag?: string) => void;

export function IssueList({ issues }: { issues: Issue[] }) {
    if (issues.length === 0) {
        return null;
    }

    return (
        <ul className="space-y-1 rounded-lg bg-rose-50 p-3 text-sm text-rose-800">
            {issues.map((issue) => (
                <li key={issue.message}>{issue.message}</li>
            ))}
        </ul>
    );
}

export function StartPanel({ flow, issues, onChange }: { flow: Flow; issues: Issue[]; onChange: Change<Flow> }) {
    const { trigger } = flow;
    const set = (changes: Partial<FlowTrigger>, tag?: string) =>
        onChange({ ...flow, trigger: { ...trigger, ...changes } }, tag);

    return (
        <div className="space-y-4">
            <h2 className="font-semibold">What starts the bot</h2>
            <IssueList issues={issues} />
            <Field label="Start with">
                <Select value={trigger.on} onChange={(event) => set({ on: event.target.value as FlowTrigger['on'] })}>
                    <option value="words">A message with certain words</option>
                    <option value="any_message">Any message</option>
                    <option value="other_bots">Only a step of another bot</option>
                </Select>
            </Field>
            {trigger.on === 'words' && (
                <>
                    <Field label="The message">
                        <Select
                            value={trigger.match}
                            onChange={(event) => set({ match: event.target.value as FlowTrigger['match'] })}
                        >
                            <option value="equals">is exactly</option>
                            <option value="starts_with">starts with</option>
                            <option value="contains">contains</option>
                        </Select>
                    </Field>
                    <Field label="One of these" hint="One per line. Capital letters make no difference.">
                        <Textarea
                            rows={4}
                            value={trigger.words.join('\n')}
                            onChange={(event) => set({ words: event.target.value.split('\n') }, 'words')}
                        />
                    </Field>
                </>
            )}
            {trigger.on !== 'other_bots' && (
                <Checkbox
                    label="Only for people who write for the first time"
                    checked={trigger.new_contacts_only}
                    onChange={(checked) => set({ new_contacts_only: checked })}
                />
            )}
            <Target
                flow={flow}
                label="First step"
                value={flow.start}
                onChange={(target) => onChange(connect(flow, null, 'next', target))}
            />
        </div>
    );
}

export function StepPanel({
    flow,
    step,
    issues,
    options,
    onChange,
    onRemove,
}: {
    flow: Flow;
    step: Step;
    issues: Issue[];
    options: Options;
    onChange: Change<Flow>;
    onRemove: () => void;
}) {
    const ways = outputs(step.action);

    return (
        <div className="space-y-4">
            <div className="flex items-center justify-between gap-2">
                <h2 className="font-semibold">{stepName(flow, step.key)}</h2>
                <button type="button" onClick={onRemove} className="text-sm text-rose-600 hover:underline">
                    Remove
                </button>
            </div>
            <IssueList issues={issues} />
            <ActionFields
                action={step.action}
                options={options}
                onChange={(action, tag) => onChange(changeAction(flow, step.key, action), tag && `${step.key}.${tag}`)}
            />
            {ways.length > 0 && (
                <fieldset className="space-y-3 border-t border-slate-200 pt-4">
                    <legend className="sr-only">What comes next</legend>
                    {ways.map((way) => (
                        <Target
                            key={way.name}
                            flow={flow}
                            label={way.name === 'next' ? 'Next step' : `${way.label}, then`}
                            value={step.paths[way.name] ?? null}
                            onChange={(target) => onChange(connect(flow, step.key, way.name, target))}
                        />
                    ))}
                </fieldset>
            )}
        </div>
    );
}

/** Connects an output without the mouse. */
function Target({
    flow,
    label,
    value,
    onChange,
}: {
    flow: Flow;
    label: string;
    value: string | null;
    onChange: (target: string | null) => void;
}) {
    return (
        <Field label={label}>
            <Select value={value ?? ''} onChange={(event) => onChange(event.target.value || null)}>
                <option value="">Nothing</option>
                {flow.steps.map((step) => (
                    <option key={step.key} value={step.key}>
                        {stepName(flow, step.key)}
                    </option>
                ))}
            </Select>
        </Field>
    );
}

function ActionFields({
    action,
    options,
    onChange,
}: {
    action: StepAction;
    options: Options;
    onChange: Change<StepAction>;
}) {
    switch (action.type) {
        case 'message':
        case 'question':
            return (
                <>
                    <ContentEditor
                        value={action.content}
                        onChange={(content) => onChange({ ...action, content: withChoiceIds(content) }, 'content')}
                        errors={{}}
                        files={options.files}
                        onUpload={options.onUpload}
                    />
                    <p className="text-xs text-slate-500">
                        Use a contact's details in curly brackets, such as {'{first_name|there}'}. The words after the
                        bar are for people whose detail is missing.
                    </p>
                    {action.type === 'question' && (
                        <QuestionFields action={action} options={options} onChange={onChange} />
                    )}
                </>
            );
        case 'template': {
            const template = options.templates.find((item) => item.id === action.message_template_id);
            const setValues = (changes: Partial<typeof action.values>) =>
                onChange({ ...action, values: { ...action.values, ...changes } }, 'values');

            return (
                <>
                    <Field label="Template" hint="A template also arrives when the person hasn't written for 24 hours.">
                        <Select
                            value={action.message_template_id ?? ''}
                            onChange={(event) => {
                                const id = event.target.value ? Number(event.target.value) : null;
                                onChange({
                                    ...action,
                                    message_template_id: id,
                                    values: startingValues(options.templates.find((item) => item.id === id)),
                                });
                            }}
                        >
                            <option value="">Choose a template</option>
                            {options.templates.map((item) => (
                                <option key={item.id} value={item.id}>
                                    {item.name}
                                </option>
                            ))}
                        </Select>
                    </Field>
                    {template && (
                        <>
                            <p className="rounded-lg bg-slate-50 p-3 text-sm whitespace-pre-wrap">{template.body}</p>
                            <BodyVariables
                                attributes={options.attributes}
                                values={action.values}
                                errors={{}}
                                onChange={setValues}
                            />
                            <HeaderAndButtonValues
                                template={template}
                                values={action.values}
                                errors={{}}
                                files={options.files}
                                onUpload={options.onUpload}
                                onChange={setValues}
                            />
                        </>
                    )}
                </>
            );
        }
        case 'tags':
        case 'lists': {
            const items = action.type === 'tags' ? options.tags : options.lists;

            return (
                <>
                    <Checklist
                        label="Add"
                        items={items}
                        chosen={action.add}
                        onChange={(add) =>
                            onChange({ ...action, add, remove: action.remove.filter((id) => !add.includes(id)) })
                        }
                    />
                    <Checklist
                        label="Remove"
                        items={items}
                        chosen={action.remove}
                        onChange={(remove) =>
                            onChange({ ...action, remove, add: action.add.filter((id) => !remove.includes(id)) })
                        }
                    />
                </>
            );
        }
        case 'attribute':
            return (
                <>
                    <AttributeInput
                        label="Attribute"
                        value={action.name}
                        names={options.attributes}
                        onChange={(name) => onChange({ ...action, name }, 'name')}
                    />
                    <VariableInput
                        label="Value"
                        value={action.value}
                        attributes={options.attributes}
                        onChange={(value) => onChange({ ...action, value }, 'value')}
                    />
                    <p className="text-xs text-slate-500">Leave the value blank to remove the attribute.</p>
                </>
            );
        case 'wait':
            return (
                <Duration
                    label="Wait for"
                    seconds={action.seconds}
                    onChange={(seconds) => onChange({ ...action, seconds }, 'seconds')}
                />
            );
        case 'call':
            return <CallFields action={action} options={options} onChange={onChange} />;
        case 'hand_over':
            return (
                <Field label="Give the conversation to" hint="Bots stay out of it until it is closed or let back in.">
                    <Select
                        value={action.user_id ?? ''}
                        onChange={(event) =>
                            onChange({ ...action, user_id: event.target.value ? Number(event.target.value) : null })
                        }
                    >
                        <option value="">Anyone on the team</option>
                        {options.users.map((user) => (
                            <option key={user.id} value={user.id}>
                                {user.name}
                            </option>
                        ))}
                    </Select>
                </Field>
            );
        case 'subscription':
            return (
                <Field label="The contact">
                    <Select
                        value={action.subscribed ? 'yes' : 'no'}
                        onChange={(event) => onChange({ ...action, subscribed: event.target.value === 'yes' })}
                    >
                        <option value="no">gets no more broadcasts</option>
                        <option value="yes">gets broadcasts again</option>
                    </Select>
                </Field>
            );
        case 'start_bot':
            return (
                <Field label="Bot to start" hint="It has to be published and switched on.">
                    <Select
                        value={action.chatbot_id ?? ''}
                        onChange={(event) =>
                            onChange({
                                ...action,
                                chatbot_id: event.target.value ? Number(event.target.value) : null,
                            })
                        }
                    >
                        <option value="">Choose a bot</option>
                        {options.others.map((bot) => (
                            <option key={bot.id} value={bot.id}>
                                {bot.name}
                            </option>
                        ))}
                    </Select>
                </Field>
            );
        case 'condition':
            return <ConditionFields action={action} options={options} onChange={onChange} />;
        case 'end':
            return <p className="text-sm text-slate-500">The bot stops here, and can start again later.</p>;
    }
}

function QuestionFields({
    action,
    options,
    onChange,
}: {
    action: Extract<StepAction, { type: 'question' }>;
    options: Options;
    onChange: Change<StepAction>;
}) {
    return (
        <>
            <Field
                label="Accept"
                hint={
                    action.answer === 'choice'
                        ? 'Ask with reply buttons or a list of options, chosen above.'
                        : undefined
                }
            >
                <Select
                    value={action.answer}
                    onChange={(event) => onChange({ ...action, answer: event.target.value as AnswerKind })}
                >
                    {Object.entries(answerLabels).map(([kind, label]) => (
                        <option key={kind} value={kind}>
                            {label}
                        </option>
                    ))}
                </Select>
            </Field>
            <AttributeInput
                label="Save the answer as (optional)"
                value={action.attribute ?? ''}
                names={options.attributes}
                onChange={(name) => onChange({ ...action, attribute: name || null }, 'attribute')}
            />
            <Field label="Say when an answer isn't valid">
                <Textarea
                    rows={2}
                    value={action.retry_message}
                    onChange={(event) => onChange({ ...action, retry_message: event.target.value }, 'retry')}
                />
            </Field>
            <Field label="Tries">
                <Input
                    type="number"
                    min={1}
                    max={10}
                    value={action.max_tries}
                    onChange={(event) => onChange({ ...action, max_tries: whole(event.target.value) }, 'tries')}
                />
            </Field>
            <Duration
                label="Give up without an answer after"
                seconds={action.timeout_minutes * 60}
                smallest={60}
                onChange={(seconds) => onChange({ ...action, timeout_minutes: seconds / 60 }, 'timeout')}
            />
        </>
    );
}

function CallFields({
    action,
    options,
    onChange,
}: {
    action: Extract<StepAction, { type: 'call' }>;
    options: Options;
    onChange: Change<StepAction>;
}) {
    return (
        <>
            <div className="grid grid-cols-[6rem_1fr] gap-2">
                <Field label="Method">
                    <Select
                        value={action.method}
                        onChange={(event) =>
                            onChange({ ...action, method: event.target.value as typeof action.method })
                        }
                    >
                        {['GET', 'POST', 'PUT'].map((method) => (
                            <option key={method}>{method}</option>
                        ))}
                    </Select>
                </Field>
                <Field label="Address">
                    <Input
                        placeholder="https://"
                        value={action.url}
                        onChange={(event) => onChange({ ...action, url: event.target.value }, 'url')}
                    />
                </Field>
            </div>
            <Pairs
                label="Fields to send"
                items={action.fields}
                onChange={(fields) => onChange({ ...action, fields }, 'fields')}
            />
            <Pairs
                label="Headers"
                items={action.headers}
                onChange={(headers) => onChange({ ...action, headers }, 'headers')}
            />
            <Rows
                label="Save from the answer"
                hint="Name a field of the JSON answer, such as order.status or items.0.name."
                items={action.saves}
                blank={{ path: '', attribute: '' }}
                onChange={(saves) => onChange({ ...action, saves }, 'saves')}
            >
                {(save, change, index) => (
                    <>
                        <Input
                            aria-label={`Field ${index + 1} of the answer`}
                            placeholder="order.status"
                            value={save.path}
                            onChange={(event) => change({ ...save, path: event.target.value })}
                        />
                        <Input
                            aria-label={`Attribute for field ${index + 1}`}
                            placeholder="attribute"
                            value={save.attribute}
                            onChange={(event) => change({ ...save, attribute: attributeName(event.target.value) })}
                        />
                    </>
                )}
            </Rows>
            <Field label="Seconds to wait for an answer">
                <Input
                    type="number"
                    min={1}
                    max={20}
                    value={action.timeout_seconds}
                    onChange={(event) => onChange({ ...action, timeout_seconds: whole(event.target.value) }, 'timeout')}
                />
            </Field>
            {options.attributes.length > 0 && (
                <p className="text-xs text-slate-500">Attributes so far: {options.attributes.join(', ')}</p>
            )}
        </>
    );
}

const comparisons: Record<Comparison, string> = {
    equals: 'is',
    not_equals: "isn't",
    contains: 'contains',
    starts_with: 'starts with',
    greater_than: 'is more than',
    less_than: 'is less than',
    is_empty: 'is missing',
    is_not_empty: 'is known',
};
const ruleLabels: Record<Rule['on'], string> = {
    last_answer: 'The last answer',
    contact: 'A contact detail',
    attribute: 'An attribute',
    tag: 'A tag',
    list: 'A list',
    subscribed: 'Subscription',
    time: 'Day and time',
};
const days = ['Mon', 'Tue', 'Wed', 'Thu', 'Fri', 'Sat', 'Sun'];

function ConditionFields({
    action,
    options,
    onChange,
}: {
    action: Extract<StepAction, { type: 'condition' }>;
    options: Options;
    onChange: Change<StepAction>;
}) {
    return (
        <>
            <Field label="It is true when">
                <Select
                    value={action.all ? 'all' : 'any'}
                    onChange={(event) => onChange({ ...action, all: event.target.value === 'all' })}
                >
                    <option value="all">every rule is true</option>
                    <option value="any">at least one rule is true</option>
                </Select>
            </Field>
            {action.rules.map((rule, index) => (
                <fieldset key={index} className="space-y-2 rounded-lg border border-slate-200 p-3">
                    <legend className="sr-only">Rule {index + 1}</legend>
                    <div className="flex gap-2">
                        <Select
                            aria-label={`What rule ${index + 1} looks at`}
                            value={rule.on}
                            onChange={(event) =>
                                onChange({
                                    ...action,
                                    rules: replaceAt(action.rules, index, newRule(event.target.value as Rule['on'])),
                                })
                            }
                        >
                            {Object.entries(ruleLabels).map(([on, label]) => (
                                <option key={on} value={on}>
                                    {label}
                                </option>
                            ))}
                        </Select>
                        <Remove
                            label={`Remove rule ${index + 1}`}
                            onClick={() => onChange({ ...action, rules: removeAt(action.rules, index) })}
                        />
                    </div>
                    <RuleFields
                        rule={rule}
                        options={options}
                        onChange={(changed) =>
                            onChange({ ...action, rules: replaceAt(action.rules, index, changed) }, `rule${index}`)
                        }
                    />
                </fieldset>
            ))}
            <Button
                type="button"
                variant="secondary"
                onClick={() => onChange({ ...action, rules: [...action.rules, newRule('last_answer')] })}
            >
                Add rule
            </Button>
        </>
    );
}

function RuleFields({ rule, options, onChange }: { rule: Rule; options: Options; onChange: (rule: Rule) => void }) {
    switch (rule.on) {
        case 'contact':
            return (
                <>
                    <Select
                        aria-label="Detail"
                        value={rule.detail}
                        onChange={(event) => onChange({ ...rule, detail: event.target.value })}
                    >
                        <option value="name">Full name</option>
                        <option value="first_name">First name</option>
                        <option value="last_name">Last name</option>
                        <option value="phone">Phone number</option>
                        <option value="email">Email address</option>
                    </Select>
                    <Compare rule={rule} onChange={onChange} />
                </>
            );
        case 'attribute':
            return (
                <>
                    <AttributeInput
                        label="Attribute"
                        value={rule.name}
                        names={options.attributes}
                        onChange={(name) => onChange({ ...rule, name })}
                    />
                    <Compare rule={rule} onChange={onChange} />
                </>
            );
        case 'last_answer':
            return <Compare rule={rule} onChange={onChange} />;
        case 'subscribed':
            return (
                <Has
                    value={rule.subscribed}
                    yes="is subscribed"
                    no="isn't subscribed"
                    onChange={(subscribed) => onChange({ ...rule, subscribed })}
                />
            );
        case 'tag':
            return (
                <>
                    <Has value={rule.has} yes="has" no="doesn't have" onChange={(has) => onChange({ ...rule, has })} />
                    <Pick
                        label="Tag"
                        items={options.tags}
                        value={rule.tag_id}
                        onChange={(tag_id) => onChange({ ...rule, tag_id })}
                    />
                </>
            );
        case 'list':
            return (
                <>
                    <Has value={rule.has} yes="is in" no="isn't in" onChange={(has) => onChange({ ...rule, has })} />
                    <Pick
                        label="List"
                        items={options.lists}
                        value={rule.contact_list_id}
                        onChange={(contact_list_id) => onChange({ ...rule, contact_list_id })}
                    />
                </>
            );
        case 'time':
            return (
                <>
                    <div className="flex flex-wrap gap-2">
                        {days.map((day, index) => (
                            <Checkbox
                                key={day}
                                label={day}
                                checked={rule.days.includes(index + 1)}
                                onChange={(checked) =>
                                    onChange({
                                        ...rule,
                                        days: checked
                                            ? [...rule.days, index + 1].sort((a, b) => a - b)
                                            : rule.days.filter((item) => item !== index + 1),
                                    })
                                }
                            />
                        ))}
                    </div>
                    <div className="grid grid-cols-2 gap-2">
                        <Field label="From">
                            <Input
                                type="time"
                                value={rule.from}
                                onChange={(event) => onChange({ ...rule, from: event.target.value })}
                            />
                        </Field>
                        <Field label="Until">
                            <Input
                                type="time"
                                value={rule.to}
                                onChange={(event) => onChange({ ...rule, to: event.target.value })}
                            />
                        </Field>
                    </div>
                    <p className="text-xs text-slate-500">
                        In the company's timezone. An end before the start means the next morning.
                    </p>
                </>
            );
    }
}

function Compare<T extends { is: Comparison; value: string }>({
    rule,
    onChange,
}: {
    rule: T;
    onChange: (rule: T) => void;
}) {
    return (
        <div className="grid grid-cols-2 gap-2">
            <Select
                aria-label="Comparison"
                value={rule.is}
                onChange={(event) => onChange({ ...rule, is: event.target.value as Comparison })}
            >
                {Object.entries(comparisons).map(([is, label]) => (
                    <option key={is} value={is}>
                        {label}
                    </option>
                ))}
            </Select>
            {rule.is !== 'is_empty' && rule.is !== 'is_not_empty' && (
                <Input
                    aria-label="Value"
                    value={rule.value}
                    onChange={(event) => onChange({ ...rule, value: event.target.value })}
                />
            )}
        </div>
    );
}

function Has({
    value,
    yes,
    no,
    onChange,
}: {
    value: boolean;
    yes: string;
    no: string;
    onChange: (value: boolean) => void;
}) {
    return (
        <Select
            aria-label="The contact"
            value={value ? 'yes' : 'no'}
            onChange={(event) => onChange(event.target.value === 'yes')}
        >
            <option value="yes">The contact {yes}</option>
            <option value="no">The contact {no}</option>
        </Select>
    );
}

function Pick({
    label,
    items,
    value,
    onChange,
}: {
    label: string;
    items: { id: number; name: string }[];
    value: number | null;
    onChange: (id: number | null) => void;
}) {
    return (
        <Select
            aria-label={label}
            value={value ?? ''}
            onChange={(event) => onChange(event.target.value ? Number(event.target.value) : null)}
        >
            <option value="">Choose</option>
            {items.map((item) => (
                <option key={item.id} value={item.id}>
                    {item.name}
                </option>
            ))}
        </Select>
    );
}

export function Checklist({
    label,
    items,
    chosen,
    onChange,
}: {
    label: string;
    items: { id: number; name: string }[];
    chosen: number[];
    onChange: (ids: number[]) => void;
}) {
    return (
        <fieldset>
            <legend className="mb-1.5 text-sm font-medium text-slate-700">{label}</legend>
            {items.length === 0 && <p className="text-xs text-slate-500">There are none yet.</p>}
            <div className="max-h-40 space-y-1 overflow-y-auto">
                {items.map((item) => (
                    <Checkbox
                        key={item.id}
                        label={item.name}
                        checked={chosen.includes(item.id)}
                        onChange={(checked) =>
                            onChange(checked ? [...chosen, item.id] : chosen.filter((id) => id !== item.id))
                        }
                    />
                ))}
            </div>
        </fieldset>
    );
}

export function Checkbox({
    label,
    checked,
    onChange,
}: {
    label: string;
    checked: boolean;
    onChange: (checked: boolean) => void;
}) {
    return (
        <label className="flex items-center gap-2 text-sm text-slate-700">
            <input
                type="checkbox"
                checked={checked}
                onChange={(event) => onChange(event.target.checked)}
                className="size-4 accent-emerald-600"
            />
            {label}
        </label>
    );
}

function AttributeInput({
    label,
    value,
    names,
    onChange,
}: {
    label: string;
    value: string;
    names: string[];
    onChange: (name: string) => void;
}) {
    const list = useId();

    return (
        <Field label={label}>
            <Input
                list={list}
                maxLength={50}
                placeholder="such as city"
                value={value}
                onChange={(event) => onChange(attributeName(event.target.value))}
            />
            <datalist id={list}>
                {names.map((name) => (
                    <option key={name} value={name} />
                ))}
            </datalist>
        </Field>
    );
}

function Duration({
    label,
    seconds,
    smallest = 1,
    onChange,
}: {
    label: string;
    seconds: number;
    smallest?: number;
    onChange: (seconds: number) => void;
}) {
    // Kept apart, or typing "60" minutes would turn into "1" hour...
    const [unit, setUnit] = useState(() => Math.max(unitOf(seconds).seconds, smallest));

    return (
        <div className="grid grid-cols-2 items-end gap-2">
            <Field label={label}>
                <Input
                    type="number"
                    min={1}
                    value={seconds / unit}
                    onChange={(event) => onChange(whole(event.target.value) * unit)}
                />
            </Field>
            <Select
                aria-label="Unit"
                value={unit}
                onChange={(event) => {
                    const next = Number(event.target.value);
                    onChange(Math.max(1, Math.round(seconds / unit)) * next);
                    setUnit(next);
                }}
            >
                {units
                    .filter((item) => item.seconds >= smallest)
                    .map((item) => (
                        <option key={item.seconds} value={item.seconds}>
                            {item.label}
                        </option>
                    ))}
            </Select>
        </div>
    );
}

function Pairs({
    label,
    items,
    onChange,
}: {
    label: string;
    items: NamedValue[];
    onChange: (items: NamedValue[]) => void;
}) {
    return (
        <Rows label={label} items={items} blank={{ name: '', value: '' }} onChange={onChange}>
            {(item, change, index) => (
                <>
                    <Input
                        aria-label={`${label}, name ${index + 1}`}
                        placeholder="Name"
                        value={item.name}
                        onChange={(event) => change({ ...item, name: event.target.value })}
                    />
                    <Input
                        aria-label={`${label}, value ${index + 1}`}
                        placeholder="Value"
                        value={item.value}
                        onChange={(event) => change({ ...item, value: event.target.value })}
                    />
                </>
            )}
        </Rows>
    );
}

function Rows<T>({
    label,
    hint,
    items,
    blank,
    onChange,
    children,
}: {
    label: string;
    hint?: string;
    items: T[];
    blank: T;
    onChange: (items: T[]) => void;
    children: (item: T, change: (item: T) => void, index: number) => ReactNode;
}) {
    return (
        <fieldset className="space-y-2">
            <legend className="text-sm font-medium text-slate-700">{label}</legend>
            {hint && <p className="text-xs text-slate-500">{hint}</p>}
            {items.map((item, index) => (
                <div key={index} className="flex gap-2">
                    {children(item, (changed) => onChange(replaceAt(items, index, changed)), index)}
                    <Remove
                        label={`Remove ${label.toLowerCase()} ${index + 1}`}
                        onClick={() => onChange(removeAt(items, index))}
                    />
                </div>
            ))}
            <Button type="button" variant="secondary" onClick={() => onChange([...items, blank])}>
                Add
            </Button>
        </fieldset>
    );
}

function Remove({ label, onClick }: { label: string; onClick: () => void }) {
    return (
        <Button type="button" variant="secondary" aria-label={label} onClick={onClick}>
            ×
        </Button>
    );
}

function attributeName(text: string): string {
    return text.toLowerCase().replaceAll(/[^a-z0-9_]/g, '_');
}

function whole(text: string): number {
    return Math.max(0, Math.round(Number(text)) || 0);
}

function replaceAt<T>(items: T[], index: number, value: T): T[] {
    return items.map((item, position) => (position === index ? value : item));
}

function removeAt<T>(items: T[], index: number): T[] {
    return items.filter((_, position) => position !== index);
}

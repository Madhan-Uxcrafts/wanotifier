import { Button, Input, Select } from '@/components/ui';
import type { SegmentCondition, SegmentField, SegmentOperator } from '@/types';
import type { EnrollmentStatus, RuleOptions, SequenceRules, StopReason } from '@/types/sequences';

const fields: Record<SegmentField, string> = { list: 'List', tag: 'Tag', attribute: 'Attribute' };

const operators: Record<SegmentField, Partial<Record<SegmentOperator, string>>> = {
    list: { equals: 'is added to', not_equals: 'is removed from' },
    tag: { equals: 'gets', not_equals: 'loses' },
    attribute: {
        equals: 'equals',
        not_equals: 'doesn’t equal',
        contains: 'contains',
        starts_with: 'starts with',
        ends_with: 'ends with',
    },
};

export const blankCondition: SegmentCondition = { field: 'tag', attribute: null, operator: 'equals', value: '' };

/** Edits rules that react to a change of a contact. */
export function RuleEditor({
    name,
    rules,
    options,
    errors,
    minimum = 0,
    onChange,
}: {
    /** The form field that holds the rules, which their errors are named after. */
    name: string;
    rules: SequenceRules;
    options: RuleOptions & { attribute_names: string[] };
    errors: Record<string, string | undefined>;
    minimum?: number;
    onChange: (rules: SequenceRules) => void;
}) {
    const { conditions } = rules;

    function replace(index: number, condition: SegmentCondition) {
        onChange({ ...rules, conditions: conditions.map((item, at) => (at === index ? condition : item)) });
    }

    return (
        <div className="space-y-3">
            {conditions.length > 1 && (
                <label className="flex items-center gap-2 text-sm text-slate-600">
                    When
                    <span className="w-56">
                        <Select
                            aria-label="How the rules are joined"
                            value={rules.joined_by}
                            onChange={(event) =>
                                onChange({ ...rules, joined_by: event.target.value as SequenceRules['joined_by'] })
                            }
                        >
                            <option value="any">any of these happens</option>
                            <option value="all">all of these are true</option>
                        </Select>
                    </span>
                </label>
            )}
            {conditions.map((condition, index) => {
                const error =
                    errors[`${name}.conditions.${index}.value`] ??
                    errors[`${name}.conditions.${index}.operator`] ??
                    errors[`${name}.conditions.${index}.attribute`];

                return (
                    <div key={index}>
                        <ConditionRow
                            condition={condition}
                            options={options}
                            onChange={(changed) => replace(index, changed)}
                            onRemove={
                                conditions.length > minimum
                                    ? () =>
                                          onChange({
                                              ...rules,
                                              conditions: conditions.filter((_, at) => at !== index),
                                          })
                                    : undefined
                            }
                        />
                        {error && <p className="mt-1 text-xs text-rose-600">{error}</p>}
                    </div>
                );
            })}
            <Button
                type="button"
                variant="secondary"
                disabled={conditions.length >= 10}
                onClick={() => onChange({ ...rules, conditions: [...conditions, blankCondition] })}
            >
                Add a rule
            </Button>
            {errors[`${name}.conditions`] && <p className="text-xs text-rose-600">{errors[`${name}.conditions`]}</p>}
        </div>
    );
}

function ConditionRow({
    condition,
    options,
    onChange,
    onRemove,
}: {
    condition: SegmentCondition;
    options: RuleOptions & { attribute_names: string[] };
    onChange: (condition: SegmentCondition) => void;
    onRemove?: () => void;
}) {
    const isAttribute = condition.field === 'attribute';
    const records = condition.field === 'list' ? options.lists : options.tags;

    return (
        <div className="flex flex-wrap gap-2 sm:flex-nowrap">
            <Select
                aria-label="What changes"
                value={condition.field}
                onChange={(event) => onChange({ ...blankCondition, field: event.target.value as SegmentField })}
            >
                {Object.entries(fields).map(([value, label]) => (
                    <option key={value} value={value}>
                        {label}
                    </option>
                ))}
            </Select>
            {isAttribute && (
                <Select
                    aria-label="Attribute"
                    value={condition.attribute ?? ''}
                    onChange={(event) => onChange({ ...condition, attribute: event.target.value || null })}
                >
                    <option value="">Choose an attribute</option>
                    {[
                        ...new Set([...options.attribute_names, ...(condition.attribute ? [condition.attribute] : [])]),
                    ].map((attribute) => (
                        <option key={attribute}>{attribute}</option>
                    ))}
                </Select>
            )}
            <Select
                aria-label="How it changes"
                value={condition.operator}
                onChange={(event) => onChange({ ...condition, operator: event.target.value as SegmentOperator })}
            >
                {Object.entries(operators[condition.field]).map(([value, label]) => (
                    <option key={value} value={value}>
                        {label}
                    </option>
                ))}
            </Select>
            {isAttribute ? (
                <Input
                    aria-label="Value"
                    placeholder="Value"
                    maxLength={500}
                    value={condition.value}
                    onChange={(event) => onChange({ ...condition, value: event.target.value })}
                />
            ) : (
                <Select
                    aria-label={fields[condition.field]}
                    value={condition.value}
                    onChange={(event) => onChange({ ...condition, value: event.target.value })}
                >
                    <option value="">Choose a {condition.field}</option>
                    {records.map((record) => (
                        <option key={record.id} value={record.id}>
                            {record.name}
                        </option>
                    ))}
                </Select>
            )}
            {onRemove && (
                <Button type="button" variant="secondary" aria-label="Remove rule" onClick={onRemove}>
                    ×
                </Button>
            )}
        </div>
    );
}

export const statusLabels: Record<EnrollmentStatus, string> = {
    active: 'In progress',
    finished: 'Finished',
    stopped: 'Stopped',
};

const statusStyles: Record<EnrollmentStatus, string> = {
    active: 'bg-sky-100 text-sky-800',
    finished: 'bg-emerald-100 text-emerald-800',
    stopped: 'bg-slate-100 text-slate-700',
};

export const stopReasons: Record<StopReason, string> = {
    unsubscribed: 'Unsubscribed',
    rule: 'Met a stop rule',
    replied: 'Replied',
    removed: 'Removed by your team',
};

export function EnrollmentBadge({ status }: { status: EnrollmentStatus }) {
    return (
        <span className={`inline-flex rounded-full px-2 py-0.5 text-xs font-medium ${statusStyles[status]}`}>
            {statusLabels[status]}
        </span>
    );
}

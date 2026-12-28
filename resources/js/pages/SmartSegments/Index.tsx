import { router, useForm, useHttp } from '@inertiajs/react';
import { type FormEvent, useEffect, useState } from 'react';

import { LocalTable } from '@/components/LocalTable';
import { Button, Dialog, EmptyState, Field, Input, Select } from '@/components/ui';
import { useCompany } from '@/hooks/useCompany';
import AppLayout from '@/layouts/AppLayout';
import {
    type ContactList,
    type SegmentCondition,
    type SegmentField,
    type SegmentGroup,
    type SegmentOperator,
    type SmartSegment,
    type Tag,
    formatDay,
} from '@/types';

interface Options {
    lists: ContactList[];
    tags: Tag[];
    attribute_names: string[];
}

interface Props extends Options {
    segments: SmartSegment[];
    counts: number[];
}

const fields: Record<SegmentField, string> = {
    list: 'Contact list',
    tag: 'Contact tag',
    attribute: 'Contact attribute',
};

const operators: Record<SegmentOperator, string> = {
    equals: 'Is equal to',
    not_equals: 'Is not equal to',
    contains: 'Contains',
    starts_with: 'Starts with',
    ends_with: 'Ends with',
};

const blank: SegmentCondition = { field: 'list', attribute: null, operator: 'equals', value: '' };

export default function Index({ segments, counts, ...options }: Props) {
    const { company, path } = useCompany();
    const [editing, setEditing] = useState<SmartSegment | 'new' | null>(null);
    const rows = segments.map((segment, index) => ({ ...segment, count: counts[index] }));

    function destroy(segment: SmartSegment) {
        if (confirm(`Delete the segment "${segment.name}"? Its contacts are kept.`)) {
            router.delete(path(`/smart-segments/${segment.id}`), { preserveScroll: true });
        }
    }

    return (
        <AppLayout
            title="Smart segments"
            actions={company.can_manage && <Button onClick={() => setEditing('new')}>Add smart segment</Button>}
        >
            <LocalTable
                rows={rows}
                searchBy={(segment) => segment.name}
                empty={
                    <EmptyState title="No smart segments yet">
                        Segments gather contacts by list, tag and attribute, and stay up to date as contacts change.
                    </EmptyState>
                }
                columns={[
                    {
                        label: 'Name',
                        sortBy: (segment) => segment.name,
                        render: (segment) => <span className="font-medium">{segment.name}</span>,
                    },
                    {
                        label: 'Contacts',
                        sortBy: (segment) => segment.count,
                        render: (segment) => segment.count.toLocaleString(),
                    },
                    {
                        label: 'Segment info',
                        render: (segment) => (
                            <span className="text-slate-600">{describe(segment.filters, options)}</span>
                        ),
                    },
                    {
                        label: 'Created',
                        sortBy: (segment) => segment.created_at,
                        render: (segment) => formatDay(segment.created_at),
                    },
                    {
                        label: 'Last modified',
                        sortBy: (segment) => segment.updated_at,
                        render: (segment) => formatDay(segment.updated_at),
                    },
                ]}
                actions={(segment) =>
                    company.can_manage && (
                        <span className="space-x-4">
                            <button onClick={() => setEditing(segment)} className="text-emerald-700 hover:underline">
                                Edit
                            </button>
                            <button onClick={() => destroy(segment)} className="text-rose-600 hover:underline">
                                Delete
                            </button>
                        </span>
                    )
                }
            />
            {editing && (
                <SegmentDialog
                    segment={editing === 'new' ? null : editing}
                    options={options}
                    onClose={() => setEditing(null)}
                />
            )}
        </AppLayout>
    );
}

function describe(filters: SegmentGroup[], options: Options): string {
    return filters
        .map((group) =>
            group.conditions
                .map((condition) => {
                    const subject = condition.field === 'attribute' ? condition.attribute : fields[condition.field];
                    const records = condition.field === 'list' ? options.lists : options.tags;
                    const value =
                        condition.field === 'attribute'
                            ? condition.value
                            : (records.find((record) => String(record.id) === condition.value)?.name ?? 'deleted');

                    return `${subject} ${operators[condition.operator].toLowerCase()} "${value}"`;
                })
                .join(' and '),
        )
        .join(', or ');
}

function SegmentDialog({
    segment,
    options,
    onClose,
}: {
    segment: SmartSegment | null;
    options: Options;
    onClose: () => void;
}) {
    const { path } = useCompany();
    const { data, setData, post, put, processing, errors } = useForm({
        name: segment?.name ?? '',
        filters: segment?.filters ?? [{ conditions: [blank] }],
    });
    const complete = data.filters.every((group) =>
        group.conditions.every(
            (condition) => condition.value !== '' && (condition.field !== 'attribute' || condition.attribute),
        ),
    );
    const count = useSegmentCount(data.filters, complete);

    function submit(event: FormEvent) {
        event.preventDefault();
        const submission = { preserveScroll: true, onSuccess: onClose };

        if (segment) {
            put(path(`/smart-segments/${segment.id}`), submission);
        } else {
            post(path('/smart-segments'), submission);
        }
    }

    function setGroup(index: number, conditions: SegmentCondition[]) {
        setData(
            'filters',
            conditions.length === 0
                ? data.filters.filter((_, position) => position !== index)
                : data.filters.map((group, position) => (position === index ? { conditions } : group)),
        );
    }

    return (
        <Dialog wide title={segment ? 'Edit smart segment' : 'Add smart segment'} onClose={onClose}>
            <form onSubmit={submit} className="space-y-5">
                <Field label="Segment name" error={errors.name} hint={`${data.name.length} / 25`}>
                    <Input maxLength={25} value={data.name} onChange={(event) => setData('name', event.target.value)} />
                </Field>

                <fieldset className="space-y-3">
                    <legend className="text-sm font-medium text-slate-700">Segment filters</legend>
                    <p role="status" className="text-sm text-slate-500">
                        {complete && count !== null
                            ? `${count.toLocaleString()} ${count === 1 ? 'contact' : 'contacts'} found`
                            : 'Fill in every condition to see how many contacts match.'}
                    </p>

                    {data.filters.map((group, index) => (
                        <div key={index} className="space-y-3">
                            {index > 0 && <p className="text-xs font-semibold text-slate-500">OR</p>}
                            <div className="space-y-2 rounded-lg border border-slate-200 p-3">
                                {group.conditions.map((condition, position) => (
                                    <ConditionRow
                                        key={position}
                                        condition={condition}
                                        options={options}
                                        removable={data.filters.length > 1 || group.conditions.length > 1}
                                        onChange={(next) =>
                                            setGroup(
                                                index,
                                                group.conditions.map((item, at) => (at === position ? next : item)),
                                            )
                                        }
                                        onRemove={() =>
                                            setGroup(
                                                index,
                                                group.conditions.filter((_, at) => at !== position),
                                            )
                                        }
                                    />
                                ))}
                                <Button
                                    type="button"
                                    variant="secondary"
                                    disabled={group.conditions.length >= 10}
                                    onClick={() => setGroup(index, [...group.conditions, blank])}
                                >
                                    + Add AND condition
                                </Button>
                            </div>
                        </div>
                    ))}
                    <Button
                        type="button"
                        variant="secondary"
                        disabled={data.filters.length >= 10}
                        onClick={() => setData('filters', [...data.filters, { conditions: [blank] }])}
                    >
                        + Add OR condition
                    </Button>
                    {errors.filters && <p className="text-xs text-rose-600">{errors.filters}</p>}
                </fieldset>

                <div className="flex justify-end gap-2">
                    <Button type="button" variant="secondary" onClick={onClose}>
                        Cancel
                    </Button>
                    <Button type="submit" disabled={processing || !complete}>
                        Save
                    </Button>
                </div>
            </form>
        </Dialog>
    );
}

function useSegmentCount(filters: SegmentGroup[], complete: boolean): number | null {
    const { path } = useCompany();
    const [count, setCount] = useState<number | null>(null);
    const { transform, post } = useHttp<{ filters: SegmentGroup[] }, { count: number }>({ filters });
    const key = JSON.stringify(filters);

    useEffect(() => {
        if (!complete) {
            return;
        }

        let current = true;
        const timer = window.setTimeout(() => {
            transform(() => ({ filters: JSON.parse(key) as SegmentGroup[] }));
            post(path('/smart-segments/preview'))
                .then((response) => current && setCount(response.count))
                .catch(() => current && setCount(null));
        }, 300);

        return () => {
            current = false;
            window.clearTimeout(timer);
        };
        // The request helpers change on every render, so only the filters may restart the lookup...
    }, [key, complete]);

    return count;
}

function ConditionRow({
    condition,
    options,
    removable,
    onChange,
    onRemove,
}: {
    condition: SegmentCondition;
    options: Options;
    removable: boolean;
    onChange: (condition: SegmentCondition) => void;
    onRemove: () => void;
}) {
    const isAttribute = condition.field === 'attribute';
    const available = (Object.keys(operators) as SegmentOperator[]).slice(0, isAttribute ? undefined : 2);
    const records = condition.field === 'list' ? options.lists : options.tags;

    return (
        <div className="flex flex-wrap gap-2 sm:flex-nowrap">
            <Select
                aria-label="Condition type"
                value={condition.field}
                onChange={(event) => onChange({ ...blank, field: event.target.value as SegmentField })}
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
                    <option value="">Select attribute</option>
                    {options.attribute_names.map((name) => (
                        <option key={name}>{name}</option>
                    ))}
                </Select>
            )}
            <Select
                aria-label="Comparison"
                value={condition.operator}
                onChange={(event) => onChange({ ...condition, operator: event.target.value as SegmentOperator })}
            >
                {available.map((operator) => (
                    <option key={operator} value={operator}>
                        {operators[operator]}
                    </option>
                ))}
            </Select>
            {isAttribute ? (
                <Input
                    aria-label="Value"
                    placeholder="Value"
                    value={condition.value}
                    onChange={(event) => onChange({ ...condition, value: event.target.value })}
                />
            ) : (
                <Select
                    aria-label={fields[condition.field]}
                    value={condition.value}
                    onChange={(event) => onChange({ ...condition, value: event.target.value })}
                >
                    <option value="">Select a {condition.field}</option>
                    {records.map((record) => (
                        <option key={record.id} value={record.id}>
                            {record.name}
                        </option>
                    ))}
                </Select>
            )}
            {removable && (
                <Button type="button" variant="secondary" aria-label="Remove condition" onClick={onRemove}>
                    ×
                </Button>
            )}
        </div>
    );
}

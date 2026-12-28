import { useForm } from '@inertiajs/react';
import type { FormEvent } from 'react';

import { ImportSteps } from '@/components/ImportSteps';
import { Button, Card, Input, LinkButton, Select } from '@/components/ui';
import { useCompany } from '@/hooks/useCompany';
import AppLayout from '@/layouts/AppLayout';
import type { ContactImport } from '@/types';

const NEW_ATTRIBUTE = 'attribute:';

const fields: Record<string, string> = {
    first_name: 'First name',
    last_name: 'Last name',
    phone: 'WhatsApp number',
    email: 'Email',
};

const guesses: [RegExp, string][] = [
    [/^(first ?name|name|full ?name)$/, 'first_name'],
    [/^(last ?name|surname)$/, 'last_name'],
    [/(phone|mobile|whats ?app|^number$)/, 'phone'],
    [/^e ?-?mail/, 'email'],
];

export default function Edit({
    contact_import,
    attribute_names,
}: {
    contact_import: ContactImport;
    attribute_names: string[];
}) {
    const { path } = useCompany();
    const { data, setData, put, processing, errors } = useForm({
        mapping: guessMapping(contact_import, attribute_names),
    });

    function choose(index: number, target: string) {
        setData(
            'mapping',
            data.mapping.map((item, position) => (position === index ? target : item)),
        );
    }

    function submit(event: FormEvent) {
        event.preventDefault();
        put(path(`/contact-imports/${contact_import.id}`));
    }

    return (
        <AppLayout title="Map fields">
            <form onSubmit={submit}>
                <Card>
                    <div className="space-y-5">
                        <ImportSteps current={2} />
                        <p className="text-sm text-slate-600">
                            {contact_import.total.toLocaleString()} rows found. Choose where each column goes. Skipped
                            columns aren't imported.
                        </p>
                        <table className="w-full text-left text-sm">
                            <thead className="border-b border-slate-200 text-xs text-slate-500 uppercase">
                                <tr>
                                    <th className="py-2 pr-4 font-medium">Sheet column</th>
                                    <th className="py-2 pr-4 font-medium">Sample data</th>
                                    <th className="py-2 font-medium">Contact field</th>
                                </tr>
                            </thead>
                            <tbody className="divide-y divide-slate-100">
                                {contact_import.columns.map((column, index) => (
                                    <tr key={index}>
                                        <td className="py-2.5 pr-4 font-medium">
                                            {column.name || `Column ${index + 1}`}
                                        </td>
                                        <td className="max-w-60 truncate py-2.5 pr-4 text-slate-600">
                                            {column.sample || '—'}
                                        </td>
                                        <td className="py-2.5">
                                            <TargetSelect
                                                column={column.name}
                                                target={data.mapping[index]}
                                                attributeNames={attribute_names}
                                                onChange={(target) => choose(index, target)}
                                            />
                                        </td>
                                    </tr>
                                ))}
                            </tbody>
                        </table>
                        {errors.mapping && <p className="text-sm text-rose-600">{errors.mapping}</p>}
                        <div className="flex justify-end gap-2">
                            <LinkButton href={path('/contact-imports')} variant="secondary">
                                Cancel
                            </LinkButton>
                            <Button type="submit" disabled={processing}>
                                Start import
                            </Button>
                        </div>
                    </div>
                </Card>
            </form>
        </AppLayout>
    );
}

function TargetSelect({
    column,
    target,
    attributeNames,
    onChange,
}: {
    column: string;
    target: string;
    attributeNames: string[];
    onChange: (target: string) => void;
}) {
    const attribute = target.startsWith(NEW_ATTRIBUTE) ? target.slice(NEW_ATTRIBUTE.length) : null;
    const isNew = attribute !== null && !attributeNames.includes(attribute);

    return (
        <span className="flex gap-2">
            <Select
                aria-label={`Contact field for ${column}`}
                value={isNew ? NEW_ATTRIBUTE : target}
                onChange={(event) =>
                    onChange(
                        event.target.value === NEW_ATTRIBUTE
                            ? NEW_ATTRIBUTE + (attributeName(column) || 'attribute')
                            : event.target.value,
                    )
                }
            >
                <option value="">Don't import</option>
                {Object.entries(fields).map(([value, label]) => (
                    <option key={value} value={value}>
                        {label}
                    </option>
                ))}
                <optgroup label="Custom attributes">
                    {attributeNames.map((name) => (
                        <option key={name} value={NEW_ATTRIBUTE + name}>
                            {name}
                        </option>
                    ))}
                    <option value={NEW_ATTRIBUTE}>New attribute…</option>
                </optgroup>
            </Select>
            {isNew && (
                <Input
                    aria-label="New attribute name"
                    value={attribute}
                    onChange={(event) => onChange(NEW_ATTRIBUTE + attributeName(event.target.value))}
                />
            )}
        </span>
    );
}

function attributeName(text: string): string {
    return text
        .toLowerCase()
        .replace(/[^a-z0-9_]+/g, '_')
        .slice(0, 50);
}

function guessMapping({ columns }: ContactImport, attributeNames: string[]): string[] {
    const used = new Set<string>();

    return columns.map((column) => {
        const name = column.name.toLowerCase().replaceAll('_', ' ').trim();
        const known = attributeNames.includes(attributeName(column.name)) && NEW_ATTRIBUTE + attributeName(column.name);
        const guess = guesses.find(([pattern]) => pattern.test(name))?.[1] ?? (known || '');
        if (used.has(guess)) {
            return '';
        }

        used.add(guess);
        return guess;
    });
}

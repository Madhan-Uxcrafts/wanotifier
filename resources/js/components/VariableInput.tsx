import { useRef, useState } from 'react';

import { Button, Field, Input, Select } from '@/components/ui';

const details = [
    { name: 'name', label: 'Full name' },
    { name: 'first_name', label: 'First name' },
    { name: 'last_name', label: 'Last name' },
    { name: 'phone', label: 'Phone number' },
];

/** Text that stands for one of the contact's details, with what to say to contacts who lack it. */
export function placeholder(detail: string, fallback: string): string {
    const words = fallback.replaceAll(/[{}]/g, '').trim();

    return words ? `{${detail}|${words}}` : `{${detail}}`;
}

/** A template variable's value, with a picker for the contact's own details. */
export function VariableInput({
    label,
    error,
    value,
    onChange,
    attributes,
}: {
    label: string;
    error?: string;
    value: string;
    onChange: (value: string) => void;
    attributes: string[];
}) {
    const container = useRef<HTMLDivElement>(null);
    const [picking, setPicking] = useState(false);
    const [detail, setDetail] = useState('first_name');
    const [fallback, setFallback] = useState('');

    function insert() {
        const input = container.current?.querySelector('input');
        const start = input?.selectionStart ?? value.length;
        const end = input?.selectionEnd ?? start;

        onChange(value.slice(0, start) + placeholder(detail, fallback) + value.slice(end));
        setPicking(false);
        setFallback('');
        input?.focus();
    }

    return (
        <div ref={container} className="space-y-2">
            <Field label={label} error={error}>
                <Input value={value} onChange={(event) => onChange(event.target.value)} />
            </Field>

            {picking ? (
                <div className="space-y-3 rounded-lg border border-slate-200 bg-slate-50 p-3">
                    <div className="grid gap-3 sm:grid-cols-2">
                        <Field label="Contact detail">
                            <Select value={detail} onChange={(event) => setDetail(event.target.value)}>
                                {details.map((item) => (
                                    <option key={item.name} value={item.name}>
                                        {item.label}
                                    </option>
                                ))}
                                {attributes.length > 0 && (
                                    <optgroup label="Custom attributes">
                                        {attributes.map((name) => (
                                            <option key={name}>{name}</option>
                                        ))}
                                    </optgroup>
                                )}
                            </Select>
                        </Field>
                        <Field label="If a contact doesn't have it">
                            <Input
                                value={fallback}
                                placeholder="there"
                                onChange={(event) => setFallback(event.target.value)}
                                onKeyDown={(event) => {
                                    if (event.key === 'Enter') {
                                        event.preventDefault();
                                        insert();
                                    }
                                }}
                            />
                        </Field>
                    </div>
                    <div className="flex gap-2">
                        <Button type="button" onClick={insert}>
                            Insert
                        </Button>
                        <Button type="button" variant="secondary" onClick={() => setPicking(false)}>
                            Close
                        </Button>
                    </div>
                </div>
            ) : (
                <button
                    type="button"
                    onClick={() => setPicking(true)}
                    className="text-xs font-medium text-emerald-700 hover:underline"
                >
                    + Insert a contact detail
                </button>
            )}
        </div>
    );
}

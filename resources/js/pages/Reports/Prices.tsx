import { useForm } from '@inertiajs/react';
import type { FormEvent } from 'react';

import { Button, Card, Field, Input, LinkButton, Select } from '@/components/ui';
import { countries } from '@/countries';
import { useCompany } from '@/hooks/useCompany';
import AppLayout from '@/layouts/AppLayout';

interface Price {
    category: string;
    calling_code: string;
    amount: string;
}

interface Props {
    currency: string | null;
    prices: Price[];
    categories: { name: string; label: string }[];
}

const codes = [...new Set(countries.map((country) => country.code))]
    .map((code) => {
        const names = countries.filter((country) => country.code === code).map((country) => country.name);

        return {
            code,
            label: names.length > 3 ? `${names.slice(0, 2).join(', ')} and others` : names.join(', '),
        };
    })
    .sort((a, b) => a.label.localeCompare(b.label));

export default function Prices({ currency, prices, categories }: Props) {
    const { path } = useCompany();
    const { data, setData, put, processing, errors } = useForm({
        currency: currency ?? '',
        prices: prices.length > 0 ? prices : [{ category: categories[0].name, calling_code: '', amount: '' }],
    });
    const messages = errors as Record<string, string | undefined>;

    function change(index: number, changes: Partial<Price>) {
        setData(
            'prices',
            data.prices.map((price, position) => (position === index ? { ...price, ...changes } : price)),
        );
    }

    function submit(event: FormEvent) {
        event.preventDefault();
        put(path('/reports/prices'), { preserveScroll: true });
    }

    return (
        <AppLayout
            title="Message prices"
            actions={
                <LinkButton href={path('/reports')} variant="secondary">
                    All reports
                </LinkButton>
            }
        >
            <div className="max-w-3xl">
                <Card title="What you pay for each delivered message">
                    <form onSubmit={submit} className="space-y-5">
                        <p className="text-sm text-slate-600">
                            Meta reports which messages it charges for, but not how much. Enter the prices from your own{' '}
                            <a
                                href="https://developers.facebook.com/documentation/business-messaging/whatsapp/pricing"
                                target="_blank"
                                rel="noreferrer"
                                className="font-medium text-emerald-700 underline"
                            >
                                Meta price list
                            </a>{' '}
                            or invoice, and reports estimate your costs with them. The country is where the contact’s
                            number is from.
                        </p>

                        <div className="max-w-40">
                            <Field label="Currency" error={errors.currency} hint="Three letters, such as INR">
                                <Input
                                    value={data.currency}
                                    maxLength={3}
                                    onChange={(event) => setData('currency', event.target.value.toUpperCase())}
                                />
                            </Field>
                        </div>

                        <ul className="space-y-4">
                            {data.prices.map((price, index) => (
                                <li
                                    key={index}
                                    className="grid items-start gap-3 border-t border-slate-100 pt-4 sm:grid-cols-[1fr_1fr_8rem_auto]"
                                >
                                    <Field label="Category" error={messages[`prices.${index}.category`]}>
                                        <Select
                                            value={price.category}
                                            onChange={(event) => change(index, { category: event.target.value })}
                                        >
                                            {categories.map((category) => (
                                                <option key={category.name} value={category.name}>
                                                    {category.label}
                                                </option>
                                            ))}
                                        </Select>
                                    </Field>
                                    <Field label="Country" error={messages[`prices.${index}.calling_code`]}>
                                        <Select
                                            value={price.calling_code}
                                            onChange={(event) => change(index, { calling_code: event.target.value })}
                                        >
                                            <option value="">All other countries</option>
                                            {codes.map(({ code, label }) => (
                                                <option key={code} value={code}>
                                                    {label} (+{code})
                                                </option>
                                            ))}
                                        </Select>
                                    </Field>
                                    <Field label="Price" error={messages[`prices.${index}.amount`]}>
                                        <Input
                                            inputMode="decimal"
                                            value={price.amount}
                                            onChange={(event) => change(index, { amount: event.target.value })}
                                        />
                                    </Field>
                                    <button
                                        type="button"
                                        onClick={() =>
                                            setData(
                                                'prices',
                                                data.prices.filter((_, position) => position !== index),
                                            )
                                        }
                                        className="justify-self-start text-sm font-medium text-rose-600 hover:underline sm:mt-8"
                                    >
                                        Remove
                                    </button>
                                </li>
                            ))}
                        </ul>

                        <div className="flex flex-wrap gap-3">
                            <Button type="submit" disabled={processing}>
                                Save prices
                            </Button>
                            <Button
                                type="button"
                                variant="secondary"
                                onClick={() =>
                                    setData('prices', [
                                        ...data.prices,
                                        { category: categories[0].name, calling_code: '', amount: '' },
                                    ])
                                }
                            >
                                Add a price
                            </Button>
                        </div>
                        <p className="text-xs text-slate-500">Remove every price to go back to counts without costs.</p>
                    </form>
                </Card>
            </div>
        </AppLayout>
    );
}

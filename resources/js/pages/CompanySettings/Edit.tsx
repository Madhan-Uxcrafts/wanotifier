import { useForm } from '@inertiajs/react';
import type { FormEvent } from 'react';

import { Button, Card, Field, Select } from '@/components/ui';
import { useCompany } from '@/hooks/useCompany';
import AppLayout from '@/layouts/AppLayout';
import { formatInTimezone } from '@/types';

export default function Edit({ timezone }: { timezone: string }) {
    const { path } = useCompany();
    const { data, setData, put, processing, errors } = useForm({ timezone });
    const now = new Date().toISOString();
    const here = Intl.DateTimeFormat().resolvedOptions().timeZone;
    // Browsers leave out UTC, and may know the saved zone by another name.
    const zones = [...new Set(['UTC', timezone, here, ...Intl.supportedValuesOf('timeZone')])].sort();

    function submit(event: FormEvent) {
        event.preventDefault();
        put(path('/company-settings'));
    }

    return (
        <AppLayout title="Settings">
            <div className="max-w-xl">
                <Card title="Time">
                    <form onSubmit={submit} className="space-y-5">
                        <Field
                            label="Timezone"
                            error={errors.timezone}
                            hint="Used when you schedule a broadcast. Broadcasts that are already scheduled still go out at the same moment."
                        >
                            <Select value={data.timezone} onChange={(event) => setData('timezone', event.target.value)}>
                                {zones.map((zone) => (
                                    <option key={zone}>{zone}</option>
                                ))}
                            </Select>
                        </Field>
                        <p className="text-sm text-slate-600">
                            It is now {formatInTimezone(now, data.timezone)} there.
                        </p>
                        {/* Some zones have two names, so their clocks tell whether they differ... */}
                        {formatInTimezone(now, here) !== formatInTimezone(now, data.timezone) && (
                            <button
                                type="button"
                                onClick={() => setData('timezone', here)}
                                className="block text-sm font-medium text-emerald-700 hover:underline"
                            >
                                Use this computer’s timezone, {here}
                            </button>
                        )}
                        <Button type="submit" disabled={processing}>
                            Save
                        </Button>
                    </form>
                </Card>
            </div>
        </AppLayout>
    );
}

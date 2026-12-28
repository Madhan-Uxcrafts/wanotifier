import { Link, useForm } from '@inertiajs/react';
import { type FormEvent, useState } from 'react';

import { ContentEditor, ContentPreview } from '@/components/content';
import { useMediaFiles } from '@/components/media';
import { Button, Card, Field, Input, LinkButton } from '@/components/ui';
import { useCompany } from '@/hooks/useCompany';
import AppLayout from '@/layouts/AppLayout';
import { type Automation, type OfficeHours, addWords, automationText } from '@/types/automations';
import type { MediaFile, MessageContent } from '@/types/messages';

import OfficeHoursEditor from './OfficeHoursEditor';
import WordsInput from './WordsInput';

interface Props {
    automation: Automation;
    media: MediaFile[];
    timezone: string;
}

export default function Edit({ automation, media, timezone }: Props) {
    const { path } = useCompany();
    const { files, remember } = useMediaFiles(media);
    const { name, about, suggestion } = automationText[automation.kind];
    const [typed, setTyped] = useState('');
    const { data, setData, transform, put, processing, errors } = useForm({
        active: automation.active_since !== null,
        content: automation.content ?? ({ type: 'text', body: suggestion } as MessageContent),
        keywords: automation.keywords,
        quiet_days: automation.quiet_days as number | '' | null,
        wait_minutes: automation.wait_minutes as number | '' | null,
        during_office_hours: automation.during_office_hours,
        office_hours: automation.office_hours as OfficeHours | null,
    });
    const fieldErrors = errors as Record<string, string | undefined>;
    const hasWords = automation.kind === 'opt_out' || automation.kind === 'opt_in';

    function submit(event: FormEvent) {
        event.preventDefault();
        transform((form) => ({
            ...form,
            keywords: addWords(form.keywords, typed),
            quiet_days: form.quiet_days || null,
            wait_minutes: form.wait_minutes || null,
        }));
        put(path(`/automations/${automation.id}`), { onSuccess: () => setTyped('') });
    }

    return (
        <AppLayout title={name}>
            <form onSubmit={submit} className="grid gap-6 xl:grid-cols-5">
                <div className="min-w-0 space-y-6 xl:col-span-3">
                    <Card title={hasWords ? 'Words' : 'When it’s sent'}>
                        <div className="space-y-5">
                            <p className="text-sm text-slate-600">{about}</p>

                            {automation.kind === 'greeting' && (
                                <>
                                    <label className="flex items-center gap-2 text-sm text-slate-700">
                                        <input
                                            type="checkbox"
                                            checked={data.quiet_days !== null}
                                            onChange={(event) =>
                                                setData('quiet_days', event.target.checked ? 30 : null)
                                            }
                                        />
                                        Greet people again when they come back after a while
                                    </label>
                                    {data.quiet_days !== null && (
                                        <Field
                                            label="Days without a message from them"
                                            error={errors.quiet_days}
                                            hint="Between 1 and 365."
                                        >
                                            <Input
                                                type="number"
                                                min={1}
                                                max={365}
                                                required
                                                value={data.quiet_days}
                                                onChange={(event) =>
                                                    setData('quiet_days', numberOf(event.target.value))
                                                }
                                            />
                                        </Field>
                                    )}
                                    <p className="text-sm text-slate-500">
                                        While you’re closed, the out of office message is sent instead if it’s on.
                                    </p>
                                </>
                            )}

                            {automation.kind === 'slow_reply' && (
                                <>
                                    <Field
                                        label="Minutes to wait for the team"
                                        error={errors.wait_minutes}
                                        hint="Up to 1,380 (23 hours), because WhatsApp allows no answer after 24."
                                    >
                                        <Input
                                            type="number"
                                            min={1}
                                            max={1380}
                                            required
                                            value={data.wait_minutes ?? ''}
                                            onChange={(event) => setData('wait_minutes', numberOf(event.target.value))}
                                        />
                                    </Field>
                                    <label className="flex items-center gap-2 text-sm text-slate-700">
                                        <input
                                            type="checkbox"
                                            checked={data.during_office_hours}
                                            onChange={(event) => setData('during_office_hours', event.target.checked)}
                                        />
                                        Only during office hours
                                    </label>
                                    <p className="text-sm text-slate-500">
                                        {data.during_office_hours
                                            ? 'For messages that come in while you’re closed, the wait starts when you open. You set the hours under Out of office, and they count even while that message is off.'
                                            : 'People can get this at night as well, on top of the out of office message.'}
                                    </p>
                                    <p className="text-sm text-slate-500">
                                        One slow reply covers everything someone has written so far. If they write again
                                        and still get no answer, a new wait starts. Closing a conversation counts as
                                        answering it, and messages from before you switched this on don’t count.
                                    </p>
                                </>
                            )}

                            {automation.kind === 'out_of_office' && data.office_hours && (
                                <OfficeHoursEditor
                                    value={data.office_hours}
                                    onChange={(hours) => setData('office_hours', hours)}
                                    errors={fieldErrors}
                                    timezone={timezone}
                                />
                            )}

                            {hasWords && (
                                <>
                                    <WordsInput
                                        words={data.keywords}
                                        typed={typed}
                                        onType={setTyped}
                                        onChange={(words) => setData('keywords', words)}
                                        error={
                                            errors.keywords ??
                                            Object.entries(fieldErrors).find(([field]) =>
                                                field.startsWith('keywords.'),
                                            )?.[1]
                                        }
                                    />
                                    <p className="text-sm text-slate-500">
                                        The whole message has to be one of these words, in upper or lower case. They
                                        work whether or not the confirmation is on.
                                    </p>
                                </>
                            )}
                        </div>
                    </Card>

                    <Card title={hasWords ? 'Confirmation' : 'Message'}>
                        <div className="space-y-5">
                            <ContentEditor
                                value={data.content}
                                onChange={(content) => setData('content', content)}
                                errors={fieldErrors}
                                files={files}
                                onUpload={remember}
                            />
                            {automation.kind === 'opt_out' && (
                                <p className="text-sm text-slate-500">
                                    If you change the words that re-subscribe people, change them here too.
                                </p>
                            )}
                            <label className="flex items-center gap-2 text-sm text-slate-700">
                                <input
                                    type="checkbox"
                                    checked={data.active}
                                    onChange={(event) => setData('active', event.target.checked)}
                                />
                                {hasWords ? 'Send this confirmation' : 'Switched on'}
                            </label>
                            <div className="flex gap-2">
                                <Button type="submit" disabled={processing}>
                                    Save
                                </Button>
                                <LinkButton href={path('/automations')} variant="secondary">
                                    Cancel
                                </LinkButton>
                            </div>
                        </div>
                    </Card>
                </div>

                <div className="min-w-0 xl:col-span-2">
                    <Card title="Preview">
                        <ContentPreview content={data.content} files={files} />
                    </Card>
                    {automation.kind === 'out_of_office' && (
                        <p className="mt-4 text-sm text-slate-500">
                            Times are in {timezone}.{' '}
                            <Link
                                href={path('/company-settings/edit')}
                                className="font-medium text-emerald-700 hover:underline"
                            >
                                Change the timezone
                            </Link>
                        </p>
                    )}
                </div>
            </form>
        </AppLayout>
    );
}

function numberOf(value: string): number | '' {
    return value === '' ? '' : Number(value);
}

import { Link, router, useForm } from '@inertiajs/react';
import { type FormEvent, useState } from 'react';

import { Button, Card, Dialog, EmptyState, Field, Input } from '@/components/ui';
import { useCompany } from '@/hooks/useCompany';
import AppLayout from '@/layouts/AppLayout';
import { sendJson } from '@/requests';
import { type Chatbot, type Totals, describeTrigger } from '@/types/chatbots';

interface Row extends Chatbot {
    has_changes: boolean;
    totals: Totals;
}

type Open = { dialog: 'create' | 'import' } | { dialog: 'rename'; chatbot: Row };

export default function Index({ chatbots }: { chatbots: Row[] }) {
    const { path } = useCompany();
    const [open, setOpen] = useState<Open | null>(null);
    const close = () => setOpen(null);

    function destroy(chatbot: Row) {
        const going = chatbot.totals.in_progress;
        const warning = going > 0 ? ` ${going} going on now will stop.` : '';
        if (confirm(`Delete “${chatbot.name}” with all its conversations?${warning}`)) {
            router.delete(path(`/chatbots/${chatbot.id}`), { preserveScroll: true });
        }
    }

    return (
        <AppLayout
            title="Chatbots"
            actions={
                <>
                    <Button variant="secondary" onClick={() => setOpen({ dialog: 'import' })}>
                        Import
                    </Button>
                    <Button onClick={() => setOpen({ dialog: 'create' })}>New chatbot</Button>
                </>
            }
        >
            <Card>
                {chatbots.length === 0 ? (
                    <EmptyState title="No chatbots yet">
                        Ask questions, sort people by their answers and hand them to the right person.
                    </EmptyState>
                ) : (
                    <div className="overflow-x-auto">
                        <table className="w-full text-left text-sm">
                            <thead className="border-b border-slate-200 text-xs text-slate-500 uppercase">
                                <tr>
                                    <th className="py-2 pr-4 font-medium">On</th>
                                    <th className="py-2 pr-4 font-medium">Chatbot</th>
                                    <th className="py-2 pr-4 font-medium">In progress</th>
                                    <th className="py-2 pr-4 font-medium">Finished</th>
                                    <th className="py-2 pr-4 font-medium">Contacts</th>
                                    <th className="py-2" />
                                </tr>
                            </thead>
                            <tbody className="divide-y divide-slate-100">
                                {chatbots.map((chatbot) => (
                                    <tr key={chatbot.id}>
                                        <td className="py-2.5 pr-4">
                                            <Switch chatbot={chatbot} />
                                        </td>
                                        <td className="max-w-sm py-2.5 pr-4">
                                            <Link
                                                href={path(`/chatbots/${chatbot.id}/edit`)}
                                                className="font-medium text-slate-900 hover:underline"
                                            >
                                                {chatbot.name}
                                            </Link>
                                            <p className="truncate text-xs text-slate-500">
                                                {chatbot.live_trigger
                                                    ? describeTrigger(chatbot.live_trigger)
                                                    : 'Not published yet'}
                                                {chatbot.live_trigger &&
                                                    chatbot.has_changes &&
                                                    ' · unpublished changes'}
                                            </p>
                                        </td>
                                        <td className="py-2.5 pr-4 tabular-nums">{chatbot.totals.in_progress}</td>
                                        <td className="py-2.5 pr-4 tabular-nums">{chatbot.totals.finished}</td>
                                        <td className="py-2.5 pr-4 tabular-nums">{chatbot.totals.contacts}</td>
                                        <td className="space-x-4 py-2.5 text-right whitespace-nowrap text-emerald-700">
                                            <Link href={path(`/chatbots/${chatbot.id}`)} className="hover:underline">
                                                Results
                                            </Link>
                                            <button
                                                onClick={() => setOpen({ dialog: 'rename', chatbot })}
                                                className="hover:underline"
                                            >
                                                Rename
                                            </button>
                                            <button
                                                onClick={() => router.post(path(`/chatbots/${chatbot.id}/copy`))}
                                                className="hover:underline"
                                            >
                                                Duplicate
                                            </button>
                                            <a
                                                href={path(`/chatbots/${chatbot.id}/export`)}
                                                className="hover:underline"
                                            >
                                                Export
                                            </a>
                                            <button
                                                onClick={() => destroy(chatbot)}
                                                className="text-rose-600 hover:underline"
                                            >
                                                Delete
                                            </button>
                                        </td>
                                    </tr>
                                ))}
                            </tbody>
                        </table>
                    </div>
                )}
            </Card>

            {chatbots.length > 0 && <WhichBot chatbots={chatbots} />}

            {open?.dialog === 'create' && (
                <NameDialog title="New chatbot" button="Create" url={path('/chatbots')} onClose={close} />
            )}
            {open?.dialog === 'rename' && (
                <NameDialog
                    title="Rename chatbot"
                    button="Save"
                    name={open.chatbot.name}
                    url={path(`/chatbots/${open.chatbot.id}`)}
                    onClose={close}
                />
            )}
            {open?.dialog === 'import' && <ImportDialog onClose={close} />}
        </AppLayout>
    );
}

function Switch({ chatbot }: { chatbot: Row }) {
    const { path } = useCompany();
    const url = path(`/chatbots/${chatbot.id}/activation`);

    return (
        <button
            role="switch"
            aria-checked={chatbot.active}
            aria-label={`${chatbot.name} is on`}
            disabled={!chatbot.active && !chatbot.live_trigger}
            title={chatbot.live_trigger ? undefined : 'Publish the chatbot first'}
            onClick={() =>
                chatbot.active
                    ? router.delete(url, { preserveScroll: true })
                    : router.post(url, {}, { preserveScroll: true })
            }
            className={`flex h-5 w-9 items-center rounded-full p-0.5 transition disabled:opacity-40 ${chatbot.active ? 'justify-end bg-emerald-600' : 'bg-slate-300'}`}
        >
            <span className="size-4 rounded-full bg-white shadow-xs" />
        </button>
    );
}

/** Says which chatbot wins, and lets people check it with a message of their own. */
function WhichBot({ chatbots }: { chatbots: Row[] }) {
    const { path } = useCompany();
    const [text, setText] = useState('');
    const [isNew, setIsNew] = useState(false);
    const [answer, setAnswer] = useState<string | null>(null);

    async function check(event: FormEvent) {
        event.preventDefault();
        const { status, body } = await sendJson<{ chatbot_id: number | null }>('POST', path('/chatbots/match'), {
            text,
            is_new_contact: isNew,
        });
        if (status !== 200 || !body) {
            setAnswer("That couldn't be checked. Try again.");

            return;
        }
        const winner = chatbots.find((chatbot) => chatbot.id === body.chatbot_id);
        setAnswer(winner ? `“${winner.name}” answers.` : 'No chatbot answers.');
    }

    return (
        <Card title="Which chatbot answers?">
            <p className="mb-4 text-sm text-slate-500">
                Only one chatbot answers a message. The closest match wins: first a message that is exactly the words,
                then one that starts with them, then one that contains them, and last any message. Between two alike,
                the longer words win, then a chatbot only for new contacts, then the older chatbot.
            </p>
            <form onSubmit={check} className="flex flex-wrap items-end gap-4">
                <div className="min-w-64 flex-1">
                    <Field label="When someone writes">
                        <Input
                            required
                            value={text}
                            onChange={(event) => {
                                setText(event.target.value);
                                setAnswer(null);
                            }}
                        />
                    </Field>
                </div>
                <label className="flex items-center gap-2 py-2 text-sm text-slate-700">
                    <input
                        type="checkbox"
                        checked={isNew}
                        onChange={(event) => {
                            setIsNew(event.target.checked);
                            setAnswer(null);
                        }}
                        className="size-4 accent-emerald-600"
                    />
                    for the first time
                </label>
                <Button variant="secondary">Check</Button>
            </form>
            <p role="status" className="mt-3 text-sm font-medium">
                {answer}
            </p>
        </Card>
    );
}

function NameDialog({
    title,
    button,
    name = '',
    url,
    onClose,
}: {
    title: string;
    button: string;
    /** The present name, when there is one to change. */
    name?: string;
    url: string;
    onClose: () => void;
}) {
    const form = useForm({ name });

    function submit(event: FormEvent) {
        event.preventDefault();
        form.submit(name ? 'put' : 'post', url, { onSuccess: onClose });
    }

    return (
        <Dialog title={title} onClose={onClose}>
            <form onSubmit={submit} className="space-y-4">
                <Field label="Name" hint="Only your team sees it." error={form.errors.name}>
                    <Input
                        required
                        maxLength={100}
                        value={form.data.name}
                        onChange={(event) => form.setData('name', event.target.value)}
                    />
                </Field>
                <Button disabled={form.processing}>{button}</Button>
            </form>
        </Dialog>
    );
}

function ImportDialog({ onClose }: { onClose: () => void }) {
    const { path } = useCompany();
    const form = useForm<{ file: File | null }>({ file: null });

    function submit(event: FormEvent) {
        event.preventDefault();
        form.post(path('/chatbots/import'), { onSuccess: onClose });
    }

    return (
        <Dialog title="Import a chatbot" onClose={onClose}>
            <form onSubmit={submit} className="space-y-4">
                <Field
                    label="Exported file"
                    hint="Templates, tags, lists and people are found by name in this company. Files and header values have to be added again."
                    error={form.errors.file}
                >
                    <input
                        type="file"
                        required
                        accept=".json,application/json"
                        onChange={(event) => form.setData('file', event.target.files?.[0] ?? null)}
                        className="block w-full text-sm"
                    />
                </Field>
                <Button disabled={form.processing}>Import</Button>
            </form>
        </Dialog>
    );
}

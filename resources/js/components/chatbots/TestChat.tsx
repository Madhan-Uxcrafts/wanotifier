import { type FormEvent, useEffect, useRef, useState } from 'react';

import { Checklist } from '@/components/chatbots/StepPanel';
import { ContentPreview } from '@/components/content';
import { Button, Field, Input, MessagePreview } from '@/components/ui';
import { sendJson } from '@/requests';
import type { ContactList, Tag } from '@/types';
import { type Flow, choices } from '@/types/chatbots';
import type { MediaFile, MessageContent } from '@/types/messages';

interface Rehearsal {
    person: Person;
    step: string | null;
    state: 'ready' | 'waiting' | 'sleeping' | 'calling' | 'ended';
    tries: number;
}

interface Person {
    name: string;
    first_name: string;
    last_name: string | null;
    phone: string;
    email: string | null;
    subscribed: boolean;
    tags: number[];
    lists: number[];
    attributes: Record<string, string>;
    last_answer: string | null;
}

type Event =
    | { type: 'message'; step: string; content: MessageContent }
    | { type: 'template'; step: string; name: string; body: string }
    | { type: 'note'; step: string | null; text: string };
type Entry = Event | { type: 'mine'; text: string };

const someone: Person = {
    name: 'Sam Example',
    first_name: 'Sam',
    last_name: 'Example',
    phone: '910000000000',
    email: null,
    subscribed: true,
    tags: [],
    lists: [],
    attributes: {},
    last_answer: null,
};

/** Talks to the draft. Nothing is sent, saved or called, and the conversation is gone when the page is left. */
export function TestChat({
    url,
    flow,
    files,
    tags,
    lists,
    save,
    onStep,
}: {
    url: string;
    flow: Flow;
    files: MediaFile[];
    tags: Tag[];
    lists: ContactList[];
    /** Saves the draft first, and says whether that worked. */
    save: () => Promise<boolean>;
    onStep: (step: string | null) => void;
}) {
    const [person, setPerson] = useState(someone);
    const [rehearsal, setRehearsal] = useState<Rehearsal | null>(null);
    const [entries, setEntries] = useState<Entry[]>([]);
    const [text, setText] = useState('');
    const [busy, setBusy] = useState(false);
    const [problem, setProblem] = useState<string | null>(null);
    const thread = useRef<HTMLDivElement>(null);
    const running = rehearsal !== null && rehearsal.state !== 'ended';
    const step = flow.steps.find((item) => item.key === rehearsal?.step);

    useEffect(() => {
        thread.current?.scrollTo({ top: thread.current.scrollHeight });
    }, [entries.length]);

    async function act(action: object, mine?: string, fresh = false) {
        if (busy) {
            return;
        }
        setBusy(true);
        setProblem(null);
        const before = fresh ? [] : entries;
        setEntries(mine === undefined ? before : [...before, { type: 'mine', text: mine }]);

        const from = fresh || !rehearsal ? { person, step: null, state: 'ready', tries: 0 } : rehearsal;
        const answer = (await save())
            ? await sendJson<{ rehearsal: Rehearsal; events: Event[] }>('POST', url, { rehearsal: from, action })
            : null;
        if (answer?.status === 200 && answer.body) {
            const { rehearsal: next, events } = answer.body;
            setRehearsal(next);
            setEntries((known) => [...known, ...events]);
            onStep(next.state === 'ended' ? null : next.step);
        } else {
            setProblem("The test chat can't be reached. Check that your changes are saved, and try again.");
        }
        setBusy(false);
    }

    function submit(event: FormEvent) {
        event.preventDefault();
        const words = text.trim();
        if (!words) {
            return;
        }
        setText('');
        if (running) {
            void act({ type: 'answer', text: words, choice: null }, words);
        } else {
            void act({ type: 'start', text: words }, words, true);
        }
    }

    const buttons =
        rehearsal?.state === 'waiting' && step?.action.type === 'question' ? choices(step.action.content) : [];

    return (
        <div className="flex h-full flex-col gap-3">
            <div className="flex items-center justify-between">
                <h2 className="font-semibold">Test chat</h2>
                {entries.length > 0 && (
                    <button
                        type="button"
                        className="text-sm text-emerald-700 hover:underline"
                        onClick={() => {
                            setRehearsal(null);
                            setEntries([]);
                            onStep(null);
                        }}
                    >
                        Start again
                    </button>
                )}
            </div>
            <p className="text-xs text-slate-500">
                Nothing is sent and no contact changes. Other systems aren't called: you choose how they answer.
            </p>

            {!rehearsal && (
                <details className="rounded-lg border border-slate-200 p-3 text-sm">
                    <summary className="cursor-pointer font-medium">Who is writing?</summary>
                    <div className="mt-3 space-y-3">
                        <Field label="Name">
                            <Input
                                value={person.name}
                                onChange={(event) => setPerson({ ...person, ...named(event.target.value) })}
                            />
                        </Field>
                        <Field label="Email">
                            <Input
                                value={person.email ?? ''}
                                onChange={(event) => setPerson({ ...person, email: event.target.value || null })}
                            />
                        </Field>
                        <Checklist
                            label="Tags"
                            items={tags}
                            chosen={person.tags}
                            onChange={(chosen) => setPerson({ ...person, tags: chosen })}
                        />
                        <Checklist
                            label="Lists"
                            items={lists}
                            chosen={person.lists}
                            onChange={(chosen) => setPerson({ ...person, lists: chosen })}
                        />
                    </div>
                </details>
            )}

            <div
                ref={thread}
                role="log"
                aria-label="Test conversation"
                className="min-h-0 flex-1 space-y-2 overflow-y-auto rounded-lg bg-[#e5ddd5] p-2"
            >
                {entries.map((entry, index) => (
                    <EntryView key={index} entry={entry} files={files} />
                ))}
            </div>

            {problem && <p className="text-sm text-rose-600">{problem}</p>}
            {buttons.length > 0 && (
                <div className="flex flex-wrap gap-2">
                    {buttons.map((choice) => (
                        <Button
                            key={choice.id}
                            type="button"
                            variant="secondary"
                            disabled={busy}
                            onClick={() => act({ type: 'answer', text: choice.title, choice: choice.id }, choice.title)}
                        >
                            {choice.title || 'Untitled'}
                        </Button>
                    ))}
                </div>
            )}
            {rehearsal?.state === 'calling' && step?.action.type === 'call' && (
                <CallAnswer
                    names={step.action.saves.map((save) => save.attribute).filter(Boolean)}
                    busy={busy}
                    onAnswer={(worked, values) => act({ type: 'call_answered', worked, values })}
                />
            )}
            {(rehearsal?.state === 'sleeping' || rehearsal?.state === 'waiting') && (
                <Button type="button" variant="secondary" disabled={busy} onClick={() => act({ type: 'skip_time' })}>
                    {rehearsal.state === 'sleeping' ? 'Skip the wait' : 'Let the time run out'}
                </Button>
            )}
            {(!running || rehearsal.state === 'waiting') && (
                <form onSubmit={submit} className="flex gap-2">
                    <Input
                        aria-label="Your message"
                        placeholder={running ? 'Answer…' : 'Write a first message…'}
                        value={text}
                        onChange={(event) => setText(event.target.value)}
                    />
                    <Button disabled={busy}>Send</Button>
                </form>
            )}
        </div>
    );
}

function EntryView({ entry, files }: { entry: Entry; files: MediaFile[] }) {
    switch (entry.type) {
        case 'mine':
            return (
                <p className="ml-auto w-fit max-w-[80%] rounded-lg bg-[#d9fdd3] px-3 py-2 text-sm whitespace-pre-wrap">
                    {entry.text}
                </p>
            );
        case 'note':
            return (
                <p className="mx-auto w-fit max-w-full rounded-md bg-white/70 px-2 py-1 text-center text-xs break-words text-slate-600">
                    {entry.text}
                </p>
            );
        case 'template':
            return <MessagePreview body={entry.body} footer={`Template ${entry.name}`} />;
        case 'message':
            return <ContentPreview content={entry.content} files={files} />;
    }
}

function CallAnswer({
    names,
    busy,
    onAnswer,
}: {
    names: string[];
    busy: boolean;
    onAnswer: (worked: boolean, values: Record<string, string>) => void;
}) {
    const [values, setValues] = useState<Record<string, string>>({});

    return (
        <div className="space-y-2 rounded-lg border border-slate-200 p-3">
            {names.map((name) => (
                <Field key={name} label={`Answer for ${name}`}>
                    <Input
                        value={values[name] ?? ''}
                        onChange={(event) => setValues({ ...values, [name]: event.target.value })}
                    />
                </Field>
            ))}
            <div className="flex gap-2">
                <Button type="button" disabled={busy} onClick={() => onAnswer(true, values)}>
                    It works
                </Button>
                <Button type="button" variant="secondary" disabled={busy} onClick={() => onAnswer(false, {})}>
                    It fails
                </Button>
            </div>
        </div>
    );
}

function named(name: string): Pick<Person, 'name' | 'first_name' | 'last_name'> {
    const [first, ...rest] = name.trim().split(/\s+/);

    return { name, first_name: first ?? '', last_name: rest.join(' ') || null };
}

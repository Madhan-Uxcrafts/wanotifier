import { router } from '@inertiajs/react';
import { useCallback, useEffect, useReducer, useRef, useState } from 'react';

import { Canvas, START } from '@/components/chatbots/Canvas';
import { type Options, StartPanel, StepPanel } from '@/components/chatbots/StepPanel';
import { TestChat } from '@/components/chatbots/TestChat';
import { useMediaFiles } from '@/components/media';
import { Button, LinkButton, Select } from '@/components/ui';
import { useCompany } from '@/hooks/useCompany';
import AppLayout from '@/layouts/AppLayout';
import { sendJson } from '@/requests';
import type { ContactList, MessageTemplate, Tag, User } from '@/types';
import {
    type Chatbot,
    type Flow,
    type History,
    type HistoryAction,
    type Issue,
    type Step,
    type StepType,
    addStep,
    connect,
    history,
    newAction,
    outputs,
    removeSteps,
    shortId,
    stepLabels,
    stepName,
} from '@/types/chatbots';
import type { MediaFile } from '@/types/messages';

interface Props {
    chatbot: Chatbot;
    flow: Flow;
    has_changes: boolean;
    issues: Issue[];
    templates: MessageTemplate[];
    media: MediaFile[];
    others: Chatbot[];
    tags: Tag[];
    lists: ContactList[];
    users: User[];
    attribute_names: string[];
}

export default function Edit(props: Props) {
    const { chatbot, templates, tags, lists, users, others } = props;
    const { path } = useCompany();
    const base = path(`/chatbots/${chatbot.id}`);
    const [state, dispatch] = useReducer(
        history as (state: History<Flow>, action: HistoryAction<Flow>) => History<Flow>,
        { past: [], present: props.flow, future: [], tag: null },
    );
    const flow = state.present;
    const draft = useDraft(`${base}/draft`, flow, props);
    const { issues } = draft;
    const [selected, setSelected] = useState<string | null>(props.flow.steps.length === 0 ? START : null);
    const [testing, setTesting] = useState(false);
    const [current, setCurrent] = useState<string | null>(null);
    const { files, remember } = useMediaFiles(props.media);
    const [publishing, setPublishing] = useState(false);
    const [notice, setNotice] = useState<string | null>(null);

    const change = useCallback((value: Flow, tag?: string) => {
        setNotice(null);
        dispatch({ type: 'change', value, tag });
    }, []);

    useEffect(() => {
        function onKey(event: KeyboardEvent) {
            const typing = event.target instanceof Element && event.target.closest('input, textarea, select');
            if (typing || !(event.metaKey || event.ctrlKey)) {
                return;
            }
            const key = event.key.toLowerCase();
            if (key === 'z' || key === 'y') {
                event.preventDefault();
                dispatch({ type: key === 'y' || event.shiftKey ? 'redo' : 'undo' });
            }
        }
        window.addEventListener('keydown', onKey);

        return () => window.removeEventListener('keydown', onKey);
    }, []);

    /** Puts the new step after the chosen one, connected if that one doesn't lead anywhere yet. */
    function add(type: StepType) {
        const previous = flow.steps.find((step) => step.key === selected);
        const from = previous?.position ?? flow.trigger_position;
        const position = { x: from.x + 300, y: from.y };
        while (flow.steps.some((step) => Math.hypot(step.position.x - position.x, step.position.y - position.y) < 80)) {
            position.y += 200;
        }

        const step: Step = { key: shortId(), position, action: newAction(type), paths: {} };
        const free = previous && outputs(previous.action).find((output) => !(output.name in previous.paths));
        const grown = addStep(flow, step);
        change(previous && free ? connect(grown, previous.key, free.name, step.key) : grown);
        setSelected(step.key);
        setTesting(false);
    }

    async function publish() {
        setPublishing(true);
        if (await draft.save()) {
            const answer = await sendJson<{ issues: Issue[] }>('POST', `${base}/publication`, {});
            if (answer.status === 201) {
                draft.published();
                setNotice(
                    chatbot.active
                        ? 'Published. New conversations use this version.'
                        : 'Published. Switch the bot on in the list of chatbots to let it answer.',
                );
            } else if (answer.body?.issues) {
                draft.setIssues(answer.body.issues);
                setNotice('Not published. Fix what is marked first.');
            } else {
                setNotice("The bot couldn't be published. Try again.");
            }
        }
        setPublishing(false);
    }

    const step = flow.steps.find((item) => item.key === selected);
    const options: Options = {
        templates,
        tags,
        lists,
        users,
        others,
        files,
        onUpload: remember,
        attributes: [...new Set([...props.attribute_names, ...flow.steps.flatMap(savedNames)])].sort(),
    };

    return (
        <AppLayout
            title={chatbot.name}
            actions={
                <>
                    <span role="status" className="text-sm text-slate-500">
                        {draft.label}
                    </span>
                    <LinkButton variant="secondary" href={path('/chatbots')}>
                        All chatbots
                    </LinkButton>
                    <Button onClick={publish} disabled={publishing || !draft.hasChanges}>
                        Publish
                    </Button>
                </>
            }
        >
            {(notice || draft.problem) && (
                <p
                    role="alert"
                    className={`rounded-lg px-4 py-3 text-sm ${draft.problem ? 'bg-rose-50 text-rose-800' : 'bg-sky-50 text-sky-900'}`}
                >
                    {draft.problem ?? notice}{' '}
                    {draft.outdated && (
                        <button className="font-medium underline" onClick={() => router.visit(`${base}/edit`)}>
                            Reload
                        </button>
                    )}
                </p>
            )}

            <div className="flex flex-wrap items-center gap-2">
                <div className="w-52">
                    <Select
                        aria-label="Add a step"
                        value=""
                        onChange={(event) => event.target.value && add(event.target.value as StepType)}
                    >
                        <option value="">Add a step…</option>
                        {Object.entries(stepLabels).map(([type, label]) => (
                            <option key={type} value={type}>
                                {label}
                            </option>
                        ))}
                    </Select>
                </div>
                <Button
                    variant="secondary"
                    disabled={state.past.length === 0}
                    onClick={() => dispatch({ type: 'undo' })}
                >
                    Undo
                </Button>
                <Button
                    variant="secondary"
                    disabled={state.future.length === 0}
                    onClick={() => dispatch({ type: 'redo' })}
                >
                    Redo
                </Button>
                <Button variant="secondary" aria-pressed={testing} onClick={() => setTesting(!testing)}>
                    {testing ? 'Close test chat' : 'Try it out'}
                </Button>
                {issues.length > 0 && (
                    <div className="ml-auto w-64">
                        <Select
                            aria-label="What to fix"
                            value=""
                            className="!border-rose-300 text-rose-800"
                            onChange={(event) => {
                                setTesting(false);
                                setSelected(issues[Number(event.target.value)].step ?? START);
                            }}
                        >
                            <option value="">{issues.length} to fix before publishing</option>
                            {issues.map((issue, index) => (
                                <option key={index} value={index}>
                                    {issue.step ? stepName(flow, issue.step) : 'Start'}: {issue.message}
                                </option>
                            ))}
                        </Select>
                    </div>
                )}
            </div>

            <div className="grid gap-4 lg:grid-cols-[1fr_22rem]">
                <div className="h-[70vh] min-h-96 overflow-hidden rounded-xl border border-slate-200 bg-white">
                    <Canvas
                        flow={flow}
                        issues={issues}
                        selected={selected}
                        current={testing ? current : null}
                        onSelect={setSelected}
                        onChange={change}
                    />
                </div>
                <aside
                    aria-label={testing ? 'Test chat' : 'Settings'}
                    className="h-[70vh] min-h-96 overflow-y-auto rounded-xl border border-slate-200 bg-white p-4"
                >
                    {testing ? (
                        <TestChat
                            url={`${base}/rehearsal`}
                            flow={flow}
                            files={files}
                            tags={tags}
                            lists={lists}
                            save={draft.save}
                            onStep={setCurrent}
                        />
                    ) : step ? (
                        <StepPanel
                            key={step.key}
                            flow={flow}
                            step={step}
                            issues={issues.filter((issue) => issue.step === step.key)}
                            options={options}
                            onChange={change}
                            onRemove={() => {
                                change(removeSteps(flow, [step.key]));
                                setSelected(null);
                            }}
                        />
                    ) : selected === START ? (
                        <StartPanel
                            flow={flow}
                            issues={issues.filter((issue) => issue.step === null)}
                            onChange={change}
                        />
                    ) : (
                        <Help />
                    )}
                </aside>
            </div>
        </AppLayout>
    );
}

function Help() {
    return (
        <div className="space-y-3 text-sm text-slate-600">
            <h2 className="font-semibold text-slate-900">Build the conversation</h2>
            <p>Choose a step to change it, or add one above. Drag from a green dot to another step to connect them.</p>
            <p>
                With the keyboard: Tab goes from step to step, Enter chooses one, the arrow keys move it, and Delete
                removes it. A chosen step's settings also say which steps come next.
            </p>
            <p>Changes are saved as a draft. Contacts only see them after you publish.</p>
        </div>
    );
}

function savedNames(step: Step): string[] {
    switch (step.action.type) {
        case 'question':
            return step.action.attribute ? [step.action.attribute] : [];
        case 'attribute':
            return step.action.name ? [step.action.name] : [];
        case 'call':
            return step.action.saves.map((save) => save.attribute).filter(Boolean);
        default:
            return [];
    }
}

interface Draft {
    issues: Issue[];
    setIssues: (issues: Issue[]) => void;
    hasChanges: boolean;
    problem: string | null;
    outdated: boolean;
    label: string;
    /** Saves what isn't saved yet, and says whether everything is saved now. */
    save: () => Promise<boolean>;
    published: () => void;
}

/** Saves the flow a moment after each change, one request at a time. */
function useDraft(
    url: string,
    flow: Flow,
    initial: { chatbot: Chatbot; issues: Issue[]; has_changes: boolean },
): Draft {
    const [issues, setIssues] = useState(initial.issues);
    const [hasChanges, setHasChanges] = useState(initial.has_changes);
    const [problem, setProblem] = useState<string | null>(null);
    const [outdated, setOutdated] = useState(false);
    const [saved, setSaved] = useState(flow);
    const latest = useRef({ flow, saved: flow, revision: initial.chatbot.draft_revision, stopped: false });
    const request = useRef<Promise<boolean> | null>(null);
    latest.current.flow = flow;

    const save = useCallback(async (): Promise<boolean> => {
        while (request.current) {
            await request.current;
        }
        const now = latest.current;
        if (now.stopped || now.flow === now.saved) {
            return !now.stopped;
        }

        const sent = now.flow;
        request.current = (async () => {
            const { status, body } = await sendJson<{ revision?: number; issues?: Issue[]; message?: string }>(
                'PUT',
                url,
                { revision: now.revision, flow: sent },
            );
            if (status === 200 && body?.revision) {
                now.revision = body.revision;
                now.saved = sent;
                setSaved(sent);
                setIssues(body.issues ?? []);
                setHasChanges(true);
                setProblem(null);

                return true;
            }
            now.stopped = status === 409;
            setOutdated(status === 409);
            setProblem(body?.message ?? "Your last changes aren't saved. They will be tried again with the next one.");

            return false;
        })();
        const worked = await request.current;
        request.current = null;

        return worked;
    }, [url]);

    useEffect(() => {
        const timer = window.setTimeout(() => void save(), 700);

        return () => window.clearTimeout(timer);
    }, [flow, save]);

    // Leaving the page right after a change must not lose it...
    useEffect(() => {
        const now = latest.current;
        const finish = () => {
            if (!now.stopped && !request.current && now.flow !== now.saved) {
                now.saved = now.flow;
                void sendJson('PUT', url, { revision: now.revision, flow: now.flow }, true);
            }
        };
        window.addEventListener('pagehide', finish);

        return () => {
            window.removeEventListener('pagehide', finish);
            finish();
        };
    }, [url]);

    return {
        issues,
        setIssues,
        hasChanges: hasChanges || saved !== flow,
        problem,
        outdated,
        label: problem ? 'Not saved' : saved === flow ? 'Draft saved' : 'Saving…',
        save,
        published: () => setHasChanges(false),
    };
}

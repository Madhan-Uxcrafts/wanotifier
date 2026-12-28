import type { Contact, Paginator } from './index';
import { type MessageContent, type TemplateValues, summarize } from './messages';

/** Mirrors `Flow` in src/models/chatbot_flow.rs. */
export interface Flow {
    trigger: FlowTrigger;
    trigger_position: Position;
    start: string | null;
    steps: Step[];
}

export interface Position {
    x: number;
    y: number;
}

export interface FlowTrigger {
    on: 'words' | 'any_message' | 'other_bots';
    words: string[];
    match: 'equals' | 'starts_with' | 'contains';
    new_contacts_only: boolean;
}

export interface Step {
    key: string;
    position: Position;
    action: StepAction;
    paths: Record<string, string>;
}

export type AnswerKind = 'text' | 'number' | 'email' | 'phone' | 'choice';

export interface Field {
    name: string;
    value: string;
}

export type StepAction =
    | { type: 'message'; content: MessageContent }
    | { type: 'template'; message_template_id: number | null; values: TemplateValues }
    | {
          type: 'question';
          content: MessageContent;
          answer: AnswerKind;
          attribute: string | null;
          retry_message: string;
          max_tries: number;
          timeout_minutes: number;
      }
    | { type: 'tags'; add: number[]; remove: number[] }
    | { type: 'lists'; add: number[]; remove: number[] }
    | { type: 'attribute'; name: string; value: string }
    | { type: 'wait'; seconds: number }
    | {
          type: 'call';
          method: 'GET' | 'POST' | 'PUT';
          url: string;
          headers: Field[];
          fields: Field[];
          timeout_seconds: number;
          saves: { path: string; attribute: string }[];
      }
    | { type: 'hand_over'; user_id: number | null }
    | { type: 'subscription'; subscribed: boolean }
    | { type: 'start_bot'; chatbot_id: number | null }
    | { type: 'condition'; all: boolean; rules: Rule[] }
    | { type: 'end' };

export type StepType = StepAction['type'];

export type Comparison =
    | 'equals'
    | 'not_equals'
    | 'contains'
    | 'starts_with'
    | 'greater_than'
    | 'less_than'
    | 'is_empty'
    | 'is_not_empty';

export type Rule =
    | { on: 'contact'; detail: string; is: Comparison; value: string }
    | { on: 'subscribed'; subscribed: boolean }
    | { on: 'tag'; tag_id: number | null; has: boolean }
    | { on: 'list'; contact_list_id: number | null; has: boolean }
    | { on: 'attribute'; name: string; is: Comparison; value: string }
    | { on: 'last_answer'; is: Comparison; value: string }
    | { on: 'time'; days: number[]; from: string; to: string };

export interface Issue {
    step: string | null;
    message: string;
}

export interface Chatbot {
    id: number;
    name: string;
    active: boolean;
    draft_revision: number;
    live_trigger: FlowTrigger | null;
    published_at: string | null;
}

export interface Totals {
    in_progress: number;
    finished: number;
    contacts: number;
}

export type SessionStatus =
    | 'running'
    | 'waiting'
    | 'sleeping'
    | 'calling'
    | 'paused'
    | 'finished'
    | 'handed_over'
    | 'taken_over'
    | 'timed_out'
    | 'stopped'
    | 'failed';

export interface ChatbotSession {
    id: number;
    status: SessionStatus;
    step: string | null;
    error: string | null;
    created_at: string;
    ended_at: string | null;
    contact: Contact;
}

export type SessionPage = Paginator<ChatbotSession>;

export interface Visit {
    id: number;
    step: string;
    kind: string;
    outcome: string | null;
    detail: string | null;
    error: string | null;
    created_at: string;
}

export const stepLabels: Record<StepType, string> = {
    message: 'Send a message',
    question: 'Ask a question',
    template: 'Send a template',
    condition: 'Condition',
    tags: 'Change tags',
    lists: 'Change lists',
    attribute: 'Set an attribute',
    subscription: 'Change subscription',
    wait: 'Wait',
    call: 'Call another system',
    hand_over: 'Hand over to the team',
    start_bot: 'Start another bot',
    end: 'End',
};

export const answerLabels: Record<AnswerKind, string> = {
    text: 'Any text',
    number: 'A number',
    email: 'An email address',
    phone: 'A phone number',
    choice: 'One of the buttons or options',
};

export const sessionLabels: Record<SessionStatus, string> = {
    running: 'Running',
    waiting: 'Waiting for an answer',
    sleeping: 'Paused by the bot',
    calling: 'Calling another system',
    paused: 'Paused by the team',
    finished: 'Finished',
    handed_over: 'Handed over',
    taken_over: 'Taken over',
    timed_out: 'No answer',
    stopped: 'Stopped',
    failed: 'Failed',
};

/** What a new step does, with settings that work as they are wherever that's possible. */
export function newAction(type: StepType): StepAction {
    const content: MessageContent = { type: 'text', body: '' };

    switch (type) {
        case 'message':
            return { type, content };
        case 'question':
            return {
                type,
                content,
                answer: 'text',
                attribute: null,
                retry_message: "Sorry, I didn't get that. Please try again.",
                max_tries: 3,
                timeout_minutes: 60,
            };
        case 'template':
            return {
                type,
                message_template_id: null,
                values: { header_media_id: null, body_params: [], button_params: [] },
            };
        case 'tags':
        case 'lists':
            return { type, add: [], remove: [] };
        case 'attribute':
            return { type, name: '', value: '' };
        case 'wait':
            return { type, seconds: 60 };
        case 'call':
            return { type, method: 'POST', url: '', headers: [], fields: [], timeout_seconds: 10, saves: [] };
        case 'hand_over':
            return { type, user_id: null };
        case 'subscription':
            return { type, subscribed: false };
        case 'start_bot':
            return { type, chatbot_id: null };
        case 'condition':
            return { type, all: true, rules: [newRule('last_answer')] };
        case 'end':
            return { type };
    }
}

export function newRule(on: Rule['on']): Rule {
    switch (on) {
        case 'contact':
            return { on, detail: 'name', is: 'equals', value: '' };
        case 'subscribed':
            return { on, subscribed: true };
        case 'tag':
            return { on, tag_id: null, has: true };
        case 'list':
            return { on, contact_list_id: null, has: true };
        case 'attribute':
            return { on, name: '', is: 'equals', value: '' };
        case 'last_answer':
            return { on, is: 'equals', value: '' };
        case 'time':
            return { on, days: [1, 2, 3, 4, 5], from: '09:00', to: '18:00' };
    }
}

/** The buttons or options of a message, with the ID that comes back when a contact chooses one. */
export function choices(content: MessageContent): { id: string; title: string }[] {
    switch (content.type) {
        case 'buttons':
            return content.buttons;
        case 'list':
            return content.sections.flatMap((section) => section.rows);
        default:
            return [];
    }
}

/** Gives every new button or option an ID, because paths are kept by ID. */
export function withChoiceIds(content: MessageContent, newId: () => string = shortId): MessageContent {
    const named = <T extends { id: string }>(items: T[]) =>
        items.map((item) => (item.id ? item : { ...item, id: newId() }));

    switch (content.type) {
        case 'buttons':
            return { ...content, buttons: named(content.buttons) };
        case 'list':
            return {
                ...content,
                sections: content.sections.map((section) => ({ ...section, rows: named(section.rows) })),
            };
        default:
            return content;
    }
}

export function shortId(): string {
    return Math.random().toString(36).slice(2, 10).padEnd(8, '0');
}

export interface Output {
    name: string;
    label: string;
}

/** The ways out of a step. Mirrors `StepAction::outputs`. */
export function outputs(action: StepAction): Output[] {
    switch (action.type) {
        case 'message':
        case 'template':
            return [
                { name: 'next', label: 'Next' },
                { name: 'failed', label: "Couldn't send" },
            ];
        case 'question':
            return [
                ...(action.answer === 'choice'
                    ? choices(action.content).map((choice) => ({
                          name: `choice:${choice.id}`,
                          label: choice.title || 'Untitled',
                      }))
                    : []),
                { name: 'answered', label: action.answer === 'choice' ? 'Any other choice' : 'Answered' },
                { name: 'invalid', label: 'Too many wrong answers' },
                { name: 'timeout', label: 'No answer' },
            ];
        case 'call':
            return [
                { name: 'success', label: 'Worked' },
                { name: 'failure', label: 'Failed' },
            ];
        case 'condition':
            return [
                { name: 'match', label: 'True' },
                { name: 'otherwise', label: 'Otherwise' },
            ];
        case 'hand_over':
        case 'start_bot':
        case 'end':
            return [];
        default:
            return [{ name: 'next', label: 'Next' }];
    }
}

/** One line about what the step does. */
export function describe(action: StepAction): string {
    switch (action.type) {
        case 'message':
        case 'question':
            return summarize(action.content) || 'No text yet';
        case 'attribute':
            return action.name ? `${action.name} = ${action.value || 'nothing'}` : 'No attribute yet';
        case 'wait':
            return duration(action.seconds);
        case 'call':
            return action.url ? `${action.method} ${action.url}` : 'No address yet';
        case 'subscription':
            return action.subscribed ? 'Subscribe' : 'Unsubscribe';
        case 'condition':
            return `${action.rules.length} ${action.rules.length === 1 ? 'rule' : 'rules'}, ${action.all ? 'all true' : 'any true'}`;
        case 'tags':
        case 'lists':
            return `Add ${action.add.length}, remove ${action.remove.length}`;
        case 'template':
            return action.message_template_id ? 'Approved template' : 'No template yet';
        case 'hand_over':
            return action.user_id ? 'To one person' : 'To anyone';
        case 'start_bot':
            return action.chatbot_id ? 'Continues there' : 'No bot yet';
        case 'end':
            return 'The conversation is over';
    }
}

export const units = [
    { seconds: 86400, label: 'days' },
    { seconds: 3600, label: 'hours' },
    { seconds: 60, label: 'minutes' },
    { seconds: 1, label: 'seconds' },
];

/** The largest unit that says it in a whole number. */
export function unitOf(seconds: number): (typeof units)[number] {
    return units.find((unit) => seconds > 0 && seconds % unit.seconds === 0) ?? units[units.length - 1];
}

export function duration(seconds: number): string {
    const unit = unitOf(seconds);
    const count = seconds / unit.seconds;

    return `${count} ${count === 1 ? unit.label.slice(0, -1) : unit.label}`;
}

export function describeTrigger(trigger: FlowTrigger): string {
    const who = trigger.new_contacts_only ? ', for new contacts' : '';

    switch (trigger.on) {
        case 'any_message':
            return `Any message${who}`;
        case 'other_bots':
            return 'Started by other bots';
        case 'words': {
            const how = { equals: 'is', starts_with: 'starts with', contains: 'contains' }[trigger.match];

            return `Message ${how} ${trigger.words.map((word) => `“${word}”`).join(' or ') || '…'}${who}`;
        }
    }
}

export function outputLabel(step: Step | undefined, name: string): string {
    return (step && outputs(step.action).find((output) => output.name === name)?.label) ?? name;
}

/** Numbered in the order of the flow, so that people can tell two steps of the same kind apart. */
export function stepName(flow: Flow, key: string): string {
    const index = flow.steps.findIndex((step) => step.key === key);

    return index < 0 ? 'A removed step' : `${index + 1}. ${stepLabels[flow.steps[index].action.type]}`;
}

export function addStep(flow: Flow, step: Step): Flow {
    return { ...flow, start: flow.start ?? step.key, steps: [...flow.steps, step] };
}

/** Changes what a step does, and drops the paths of outputs that it no longer has. */
export function changeAction(flow: Flow, key: string, action: StepAction): Flow {
    const names = new Set(outputs(action).map((output) => output.name));

    return {
        ...flow,
        steps: flow.steps.map((step) =>
            step.key === key
                ? {
                      ...step,
                      action,
                      paths: Object.fromEntries(Object.entries(step.paths).filter(([name]) => names.has(name))),
                  }
                : step,
        ),
    };
}

/** Removes steps with every path that leads to them. */
export function removeSteps(flow: Flow, keys: string[]): Flow {
    return {
        ...flow,
        start: flow.start && keys.includes(flow.start) ? null : flow.start,
        steps: flow.steps
            .filter((step) => !keys.includes(step.key))
            .map((step) => ({
                ...step,
                paths: Object.fromEntries(Object.entries(step.paths).filter(([, target]) => !keys.includes(target))),
            })),
    };
}

/** `source` is a step, or `null` for the start of the bot. Without a `target`, the output leads nowhere. */
export function connect(flow: Flow, source: string | null, output: string, target: string | null): Flow {
    if (source === null) {
        return { ...flow, start: target };
    }

    return {
        ...flow,
        steps: flow.steps.map((step) => {
            if (step.key !== source) {
                return step;
            }
            const { [output]: _, ...paths } = step.paths;

            return { ...step, paths: target ? { ...paths, [output]: target } : paths };
        }),
    };
}

/** What can be undone and done again. */
export interface History<T> {
    past: T[];
    present: T;
    future: T[];
    /** Names the last change, so that typing one text is undone at once instead of letter by letter. */
    tag: string | null;
}

export type HistoryAction<T> = { type: 'change'; value: T; tag?: string } | { type: 'undo' } | { type: 'redo' };

export function history<T>(state: History<T>, action: HistoryAction<T>): History<T> {
    switch (action.type) {
        case 'change': {
            const tag = action.tag ?? null;
            const continues = tag !== null && tag === state.tag;

            return {
                past: continues ? state.past : [...state.past, state.present].slice(-100),
                present: action.value,
                future: [],
                tag,
            };
        }
        case 'undo':
            return state.past.length === 0
                ? state
                : {
                      past: state.past.slice(0, -1),
                      present: state.past[state.past.length - 1],
                      future: [state.present, ...state.future],
                      tag: null,
                  };
        case 'redo':
            return state.future.length === 0
                ? state
                : {
                      past: [...state.past, state.present],
                      present: state.future[0],
                      future: state.future.slice(1),
                      tag: null,
                  };
    }
}

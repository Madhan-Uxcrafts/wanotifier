import { describe as group, expect, test } from 'vite-plus/test';

import {
    type Flow,
    type History,
    type Step,
    addStep,
    changeAction,
    connect,
    duration,
    history,
    newAction,
    outputs,
    removeSteps,
    withChoiceIds,
} from './chatbots';

const empty: Flow = {
    trigger: { on: 'any_message', words: [], match: 'equals', new_contacts_only: false },
    trigger_position: { x: 0, y: 0 },
    start: null,
    steps: [],
};
const step = (key: string, type: Step['action']['type'] = 'message'): Step => ({
    key,
    position: { x: 0, y: 0 },
    action: newAction(type),
    paths: {},
});

group('editing a flow', () => {
    test('the first step becomes the start', () => {
        const flow = addStep(addStep(empty, step('a')), step('b'));

        expect(flow.start).toBe('a');
    });

    test('removing a step removes the paths to it', () => {
        let flow = addStep(addStep(empty, step('a')), step('b'));
        flow = connect(flow, 'a', 'next', 'b');
        expect(flow.steps[0].paths).toEqual({ next: 'b' });

        expect(removeSteps(flow, ['b']).steps[0].paths).toEqual({});
        expect(removeSteps(flow, ['a']).start).toBeNull();
        expect(connect(flow, 'a', 'next', null).steps[0].paths).toEqual({});
    });

    test('paths of removed choices go away', () => {
        const question = newAction('question');
        if (question.type !== 'question') {
            throw new Error('expected a question');
        }
        const asking = (ids: string[]) => ({
            ...question,
            answer: 'choice' as const,
            content: {
                type: 'buttons' as const,
                header: null,
                body: 'Which?',
                footer: null,
                buttons: ids.map((id) => ({ id, title: id })),
            },
        });
        let flow = addStep(empty, { ...step('a'), action: asking(['x', 'y']) });
        flow = connect(connect(flow, 'a', 'choice:x', 'a'), 'a', 'choice:y', 'a');

        expect(outputs(flow.steps[0].action).map((output) => output.name)).toEqual([
            'choice:x',
            'choice:y',
            'answered',
            'invalid',
            'timeout',
        ]);
        expect(changeAction(flow, 'a', asking(['y'])).steps[0].paths).toEqual({ 'choice:y': 'a' });
    });

    test('new buttons get an ID and old ones keep theirs', () => {
        const content = withChoiceIds(
            {
                type: 'buttons',
                header: null,
                body: '',
                footer: null,
                buttons: [
                    { id: 'old', title: 'A' },
                    { id: '', title: 'B' },
                ],
            },
            () => 'new',
        );

        expect(content.type === 'buttons' && content.buttons.map((button) => button.id)).toEqual(['old', 'new']);
    });
});

group('undo and redo', () => {
    const start: History<number> = { past: [], present: 1, future: [], tag: null };

    test('go back and forth, until something else changes', () => {
        let state = history(start, { type: 'change', value: 2 });
        state = history(state, { type: 'change', value: 3 });
        state = history(state, { type: 'undo' });
        expect(state.present).toBe(2);
        expect(history(state, { type: 'redo' }).present).toBe(3);

        state = history(state, { type: 'change', value: 4 });
        expect(history(state, { type: 'redo' }).present).toBe(4);
        expect(history(start, { type: 'undo' })).toBe(start);
    });

    test('typing counts as one change', () => {
        let state = history(start, { type: 'change', value: 2, tag: 'a' });
        state = history(state, { type: 'change', value: 3, tag: 'a' });
        state = history(state, { type: 'change', value: 4, tag: 'b' });

        state = history(state, { type: 'undo' });
        expect(state.present).toBe(3);
        expect(history(state, { type: 'undo' }).present).toBe(1);
    });
});

test('durations use the largest whole unit', () => {
    expect([1, 60, 5400, 7200, 86400].map(duration)).toEqual([
        '1 second',
        '1 minute',
        '90 minutes',
        '2 hours',
        '1 day',
    ]);
});

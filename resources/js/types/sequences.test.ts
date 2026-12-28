import { describe, expect, it } from 'vitest';

import { describeRules, describeTiming, isComplete } from './sequences';

const options = { lists: [{ id: 1, name: 'Shop' }], tags: [{ id: 1, name: 'VIP' }] };

describe('describeRules', () => {
    it('tells lists, tags and attributes apart', () => {
        const conditions = [
            { field: 'list', attribute: null, operator: 'equals', value: '1' },
            { field: 'tag', attribute: null, operator: 'not_equals', value: '1' },
            { field: 'attribute', attribute: 'city', operator: 'starts_with', value: 'Pu' },
        ] as const;

        expect(describeRules({ joined_by: 'any', conditions: [...conditions] }, options)).toBe(
            'added to the list “Shop” or loses the tag “VIP” or city comes to start with “Pu”',
        );
        expect(describeRules({ joined_by: 'all', conditions: conditions.slice(0, 2) }, options)).toBe(
            'added to the list “Shop” and loses the tag “VIP”',
        );
    });
});

describe('describeTiming', () => {
    it('names the wait, the days and the hours', () => {
        const step = {
            wait_amount: 1,
            wait_unit: 'days',
            weekdays: [5, 1],
            send_from: '09:00',
            send_until: null,
        } as const;

        expect(describeTiming({ ...step, weekdays: [...step.weekdays] }, false)).toBe(
            '1 day after the previous message, on Mon, Fri, 09:00 to midnight',
        );
        expect(
            describeTiming(
                { wait_amount: 0, wait_unit: 'hours', weekdays: [], send_from: null, send_until: null },
                true,
            ),
        ).toBe('Right after joining');
    });
});

describe('isComplete', () => {
    it('needs a value, and a name for attributes', () => {
        const condition = { field: 'attribute', attribute: null, operator: 'equals', value: 'x' } as const;

        expect(isComplete({ joined_by: 'any', conditions: [] })).toBe(true);
        expect(isComplete({ joined_by: 'any', conditions: [condition] })).toBe(false);
        expect(isComplete({ joined_by: 'any', conditions: [{ ...condition, attribute: 'city' }] })).toBe(true);
    });
});

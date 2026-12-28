import { expect, it } from 'vite-plus/test';

import { addWords, describeHours } from './automations';

it('describes office hours briefly', () => {
    const weekday = [
        { opens_at: '09:00:00', closes_at: '13:00:00' },
        { opens_at: '14:00:00', closes_at: '18:00:00' },
    ];
    const saturday = [{ opens_at: '20:00', closes_at: '00:00' }];

    expect(describeHours({ days: [weekday, weekday, [], weekday, weekday, saturday, []], days_off: [] })).toBe(
        'Mon–Tue 09:00–13:00, 14:00–18:00; Thu–Fri 09:00–13:00, 14:00–18:00; Sat 20:00–24:00',
    );
});

it('adds each typed word once, whatever its case', () => {
    expect(addWords(['STOP'], 'stop, Cancel , ,cancel')).toEqual(['STOP', 'Cancel']);
});

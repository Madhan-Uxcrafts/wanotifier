import { describe, expect, it } from 'vite-plus/test';

import { axisTicks, formatDate, formatMoney, sortRows } from './reports';

describe('axisTicks', () => {
    it('covers the highest number with round, whole steps', () => {
        expect(axisTicks(0)).toEqual([0, 1]);
        expect(axisTicks(3)).toEqual([0, 1, 2, 3]);
        expect(axisTicks(870)).toEqual([0, 500, 1000]);
        expect(axisTicks(35_000)).toEqual([0, 10_000, 20_000, 30_000, 40_000]);
    });
});

describe('formatMoney', () => {
    it('keeps the small amounts that one message costs', () => {
        expect(formatMoney(10_700, 'USD')).toContain('0.0107');
        expect(formatMoney(1_234_500_000, 'USD')).toContain('1,234.50');
    });
});

describe('formatDate', () => {
    it('shows the day itself in every timezone', () => {
        expect(formatDate('2026-12-28')).toBe('28 Dec 2026');
        expect(formatDate('2026-12-01', false)).toBe('1 Dec');
    });
});

describe('sortRows', () => {
    it('sorts numbers and links, with empty cells last', () => {
        const rows = [
            [{ text: 'B', path: '/b' }, 9],
            [{ text: 'A', path: '/a' }, null],
            [{ text: 'C', path: '/c' }, 10],
        ];

        expect(sortRows(rows, 0, 'asc').map((row) => row[1])).toEqual([null, 9, 10]);
        expect(sortRows(rows, 1, 'desc').map((row) => row[1])).toEqual([10, 9, null]);
        expect(sortRows(rows, 1, 'asc').map((row) => row[1])).toEqual([9, 10, null]);
    });
});

import { describe, expect, it } from 'vite-plus/test';

import { joinPhone, type Phone, splitPhone, typePhone } from './countries';

/** Types one key at a time, as a person does, and returns the number that the form would save. */
function type(keys: string, iso = 'IN'): string {
    let phone: Phone = { iso, number: '' };
    for (const key of keys) {
        phone = typePhone(phone, phone.number + key);
    }

    return joinPhone(phone).replace(/\D/g, '');
}

describe('the phone field', () => {
    it('recognises an international number while it is being typed', () => {
        expect(type('+447911123456')).toBe('447911123456');
        expect(type('+358 40 1234567')).toBe('358401234567');
        expect(type('+919876543210', 'GB')).toBe('919876543210');
    });

    it('keeps the country and the text until a calling code matches', () => {
        expect(typePhone({ iso: 'GB', number: '' }, '+')).toEqual({ iso: 'GB', number: '+' });
        expect(joinPhone({ iso: 'GB', number: '+35' })).toBe('+35');
    });

    it('drops the 0 that is only dialled inside a country', () => {
        expect(type('07911 123456', 'GB')).toBe('447911123456');
        expect(type('+44 (0)7911 123456')).toBe('447911123456');
        expect(type('06 20 123 4567', 'HU')).toBe('36201234567');
    });

    it('keeps the 0 where it is part of the number', () => {
        expect(type('06 1234 5678', 'IT')).toBe('390612345678');
    });

    it('leaves a saved number as it is', () => {
        expect(splitPhone('919876543210')).toEqual({ iso: 'IN', number: '9876543210' });
        expect(joinPhone(splitPhone('919876543210'))).toBe('+91 9876543210');
    });
});

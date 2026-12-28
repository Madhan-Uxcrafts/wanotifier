import { expect, it } from 'vite-plus/test';

import { listFields, parseRequest, sampleRecipient, valueFields } from './requestFields';

const order = {
    order: { number: 1042, paid: true, note: null },
    buyers: [{ mobile: '919876543210', name: 'Asha' }],
    labels: ['new'],
};

it('lists the fields of a request with an example of each', () => {
    expect(valueFields(order)).toEqual([
        { path: 'order.number', example: '1042' },
        { path: 'order.paid', example: 'true' },
        { path: 'buyers.0.mobile', example: '919876543210' },
        { path: 'buyers.0.name', example: 'Asha' },
        { path: 'labels.0', example: 'new' },
    ]);
});

it('offers only lists of objects as recipients', () => {
    expect(listFields(order)).toEqual(['buyers']);
});

it('reads the first recipient, or the whole request without a list', () => {
    expect(sampleRecipient(order, 'buyers')).toEqual({ mobile: '919876543210', name: 'Asha' });
    expect(sampleRecipient(order, null)).toBe(order);
    expect(sampleRecipient(order, 'missing.path')).toBeUndefined();
});

it('accepts only JSON objects as a request', () => {
    expect(parseRequest('{"a": 1}')).toEqual({ a: 1 });
    expect(parseRequest('[1]')).toBeNull();
    expect(parseRequest('{oops')).toBeNull();
});

import { describe, expect, it } from 'vite-plus/test';

import { type MessageContent, type QuickReply, changeType, matchQuickReplies, summarize } from './messages';

const replies: QuickReply[] = [
    { id: 1, shortcut: 'address', content: { type: 'text', body: 'We are on MG Road.' } },
    { id: 2, shortcut: 'hours', content: { type: 'text', body: 'We open at 9.' } },
    { id: 3, shortcut: 'menu', content: { type: 'image', media_id: 4, caption: 'Our menu and hours' } },
];

function shortcuts(text: string) {
    return matchQuickReplies(replies, text)?.map((reply) => reply.shortcut);
}

describe('the quick reply picker', () => {
    it('opens on a slash and narrows down as you type', () => {
        expect(shortcuts('/')).toEqual(['address', 'hours', 'menu']);
        expect(shortcuts('/Ho')).toEqual(['hours', 'menu']);
        expect(shortcuts('/nothing')).toEqual([]);
    });

    it('stays closed for ordinary text', () => {
        expect(shortcuts('')).toBeUndefined();
        expect(shortcuts('9/10')).toBeUndefined();
        expect(shortcuts('/hours please')).toBeUndefined();
    });
});

describe('message content', () => {
    it('keeps the words when its type changes', () => {
        const photo = changeType({ type: 'text', body: 'Look' }, 'image');
        expect(photo).toEqual({ type: 'image', media_id: null, caption: 'Look' });

        const buttons = changeType(photo, 'buttons');
        expect(buttons).toMatchObject({ type: 'buttons', body: 'Look', buttons: [{ title: '' }] });
        expect(changeType(buttons, 'text')).toEqual({ type: 'text', body: 'Look' });
    });

    it('has one readable line', () => {
        const file: MessageContent = { type: 'document', media_id: 1, caption: null };
        expect(summarize(file)).toBe('Document');
        expect(summarize({ ...file, caption: 'Price list' })).toBe('Document: Price list');
    });
});

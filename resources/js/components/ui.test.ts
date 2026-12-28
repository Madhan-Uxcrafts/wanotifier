import { expect, it, vi } from 'vite-plus/test';

import { Dialog } from './ui';

// There is no browser here, and the dialog only needs its hooks to open itself.
vi.mock(import('react'), async (original) => ({
    ...(await original()),
    useEffect: () => {},
    useRef: () => ({ current: null }),
}));

it('stays open when a file field inside it is cancelled', () => {
    const onClose = vi.fn();
    const { onCancel } = Dialog({ title: 'Add contact', onClose, children: null }).props;
    const dialog = {};

    onCancel({ target: {}, currentTarget: dialog, preventDefault() {} });
    expect(onClose).not.toHaveBeenCalled();

    onCancel({ target: dialog, currentTarget: dialog, preventDefault() {} });
    expect(onClose).toHaveBeenCalledOnce();
});

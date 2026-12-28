import { useState } from 'react';

import { Button } from '@/components/ui';

export function CodeBlock({ children }: { children: string }) {
    return (
        <pre
            tabIndex={0}
            className="overflow-x-auto rounded-lg bg-slate-900 p-4 font-mono text-xs leading-relaxed text-slate-100"
        >
            {children}
        </pre>
    );
}

/** A value to copy into another system, such as a key or a URL. */
export function CopyField({ label, value }: { label: string; value: string }) {
    const [copied, setCopied] = useState(false);

    async function copy() {
        await navigator.clipboard.writeText(value);
        setCopied(true);
    }

    return (
        <div className="flex items-center gap-2">
            <code
                aria-label={label}
                className="min-w-0 flex-1 rounded-lg border border-slate-200 bg-slate-50 px-3 py-2 text-sm break-all"
            >
                {value}
            </code>
            <Button type="button" variant="secondary" onClick={copy}>
                {copied ? 'Copied' : 'Copy'}
            </Button>
        </div>
    );
}

export function prettyJson(text: string): string {
    try {
        return JSON.stringify(JSON.parse(text), null, 2);
    } catch {
        return text;
    }
}

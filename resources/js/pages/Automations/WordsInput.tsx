import type { KeyboardEvent } from 'react';

import { Field, Input } from '@/components/ui';
import { addWords } from '@/types/automations';

export default function WordsInput({
    words,
    typed,
    onType,
    onChange,
    error,
}: {
    words: string[];
    typed: string;
    onType: (typed: string) => void;
    onChange: (words: string[]) => void;
    error?: string;
}) {
    function add() {
        onChange(addWords(words, typed));
        onType('');
    }

    function onKeyDown(event: KeyboardEvent) {
        if (event.key === 'Enter' || event.key === ',') {
            event.preventDefault();
            add();
        }
    }

    return (
        <div className="space-y-2">
            <Field label="Add a word or phrase" error={error} hint="Press Enter after each one.">
                <Input
                    value={typed}
                    maxLength={100}
                    onChange={(event) => onType(event.target.value)}
                    onKeyDown={onKeyDown}
                    onBlur={add}
                />
            </Field>
            <div className="flex flex-wrap gap-1.5">
                {words.map((word) => (
                    <span
                        key={word}
                        className="inline-flex items-center gap-1 rounded-md bg-slate-100 px-2 py-0.5 text-sm"
                    >
                        {word}
                        <button
                            type="button"
                            aria-label={`Remove ${word}`}
                            onClick={() => onChange(words.filter((known) => known !== word))}
                            className="text-slate-500 hover:text-rose-600"
                        >
                            ×
                        </button>
                    </span>
                ))}
            </div>
        </div>
    );
}

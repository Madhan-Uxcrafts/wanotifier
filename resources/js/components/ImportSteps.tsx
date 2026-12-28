export function ImportSteps({ current }: { current: 1 | 2 }) {
    return (
        <ol className="flex gap-6 text-sm">
            {['Upload file', 'Map fields', 'Import'].map((label, index) => (
                <li
                    key={label}
                    aria-current={index + 1 === current ? 'step' : undefined}
                    className="flex items-center gap-2 text-slate-500 aria-[current=step]:font-medium aria-[current=step]:text-emerald-700"
                >
                    <span className="flex size-6 items-center justify-center rounded-full border border-current text-xs">
                        {index + 1}
                    </span>
                    {label}
                </li>
            ))}
        </ol>
    );
}

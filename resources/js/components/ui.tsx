import { Link } from '@inertiajs/react';
import { useEffect, useRef } from 'react';
import type {
    ButtonHTMLAttributes,
    InputHTMLAttributes,
    ReactNode,
    SelectHTMLAttributes,
    TextareaHTMLAttributes,
} from 'react';

import type { ConversationStatus, MessageStatus, Paginator, Tag, TagColor, TemplateStatus } from '@/types';

const field =
    'block w-full rounded-lg border border-slate-300 bg-white px-3 py-2 text-sm text-slate-900 shadow-xs placeholder:text-slate-400 focus:border-emerald-500 focus:ring-2 focus:ring-emerald-500/20 focus:outline-none disabled:bg-slate-50';

export function Button({
    variant = 'primary',
    className = '',
    ...props
}: ButtonHTMLAttributes<HTMLButtonElement> & { variant?: 'primary' | 'secondary' | 'danger' }) {
    const styles = {
        primary: 'bg-emerald-600 text-white hover:bg-emerald-700',
        secondary: 'border border-slate-300 bg-white text-slate-700 hover:bg-slate-50',
        danger: 'bg-rose-600 text-white hover:bg-rose-700',
    };

    return (
        <button
            {...props}
            className={`inline-flex items-center justify-center gap-2 rounded-lg px-4 py-2 text-sm font-medium transition disabled:cursor-not-allowed disabled:opacity-50 ${styles[variant]} ${className}`}
        />
    );
}

export function LinkButton({
    href,
    children,
    variant = 'primary',
}: {
    href: string;
    children: ReactNode;
    variant?: 'primary' | 'secondary';
}) {
    const styles =
        variant === 'primary'
            ? 'bg-emerald-600 text-white hover:bg-emerald-700'
            : 'border border-slate-300 bg-white text-slate-700 hover:bg-slate-50';

    return (
        <Link
            href={href}
            className={`inline-flex items-center gap-2 rounded-lg px-4 py-2 text-sm font-medium transition ${styles}`}
        >
            {children}
        </Link>
    );
}

export function Input(props: InputHTMLAttributes<HTMLInputElement>) {
    return <input {...props} className={`${field} ${props.className ?? ''}`} />;
}

export function Textarea(props: TextareaHTMLAttributes<HTMLTextAreaElement>) {
    return <textarea {...props} className={`${field} ${props.className ?? ''}`} />;
}

export function Select(props: SelectHTMLAttributes<HTMLSelectElement>) {
    return <select {...props} className={`${field} ${props.className ?? ''}`} />;
}

export function Field({
    label,
    error,
    hint,
    children,
}: {
    label: string;
    error?: string;
    hint?: ReactNode;
    children: ReactNode;
}) {
    return (
        <label className="block space-y-1.5">
            <span className="text-sm font-medium text-slate-700">{label}</span>
            {children}
            {hint && !error && <span className="block text-xs text-slate-500">{hint}</span>}
            {error && <span className="block text-xs text-rose-600">{error}</span>}
        </label>
    );
}

export function Card({ title, actions, children }: { title?: string; actions?: ReactNode; children: ReactNode }) {
    return (
        <section className="rounded-xl border border-slate-200 bg-white shadow-xs">
            {(title || actions) && (
                <header className="flex items-center justify-between gap-4 border-b border-slate-200 px-5 py-3.5">
                    {title && <h2 className="text-sm font-semibold text-slate-900">{title}</h2>}
                    {actions}
                </header>
            )}
            <div className="p-5">{children}</div>
        </section>
    );
}

export function Dialog({
    title,
    onClose,
    wide = false,
    children,
}: {
    title: string;
    onClose: () => void;
    wide?: boolean;
    children: ReactNode;
}) {
    const dialog = useRef<HTMLDialogElement>(null);

    useEffect(() => {
        const element = dialog.current;
        element?.showModal();
        // The browser focuses the close button, and React's autoFocus runs too early to prevent it.
        element?.querySelector<HTMLElement>('form input, form select, form textarea')?.focus();

        return () => element?.close();
    }, []);

    return (
        <dialog
            ref={dialog}
            aria-label={title}
            onCancel={(event) => {
                // A file field's own "cancel" bubbles up to here...
                if (event.target !== event.currentTarget) {
                    return;
                }
                event.preventDefault();
                onClose();
            }}
            className={`m-auto w-full rounded-xl bg-white p-0 text-slate-900 shadow-xl backdrop:bg-slate-900/50 ${wide ? 'max-w-3xl' : 'max-w-xl'}`}
        >
            <header className="flex items-center justify-between border-b border-slate-200 px-5 py-3.5">
                <h2 className="font-semibold">{title}</h2>
                <button
                    type="button"
                    aria-label="Close"
                    onClick={onClose}
                    className="rounded-md px-2 text-xl leading-none text-slate-500 hover:bg-slate-100"
                >
                    ×
                </button>
            </header>
            <div className="p-5">{children}</div>
        </dialog>
    );
}

export function SortButton({
    label,
    direction,
    onClick,
}: {
    label: string;
    direction: 'asc' | 'desc' | null;
    onClick: () => void;
}) {
    return (
        <button
            type="button"
            onClick={onClick}
            className="inline-flex items-center gap-1 uppercase hover:text-slate-900"
        >
            {label}
            <span aria-hidden className={direction ? 'text-emerald-600' : 'text-slate-300'}>
                {direction === 'asc' ? '↑' : direction === 'desc' ? '↓' : '⇅'}
            </span>
        </button>
    );
}

export function PageSize({ value, onChange }: { value: number; onChange: (value: number) => void }) {
    return (
        <label className="flex items-center gap-2 text-sm text-slate-500">
            Show
            <select
                value={value}
                onChange={(event) => onChange(Number(event.target.value))}
                className="rounded-md border border-slate-300 bg-white px-2 py-1"
            >
                {[10, 25, 50, 100, 250].map((size) => (
                    <option key={size}>{size}</option>
                ))}
            </select>
            entries
        </label>
    );
}

const statusStyles: Record<
    | TemplateStatus
    | MessageStatus
    | ConversationStatus
    | 'subscribed'
    | 'unsubscribed'
    | 'sending'
    | 'not sent'
    | 'scheduled'
    | 'active'
    | 'paused'
    | 'processing'
    | 'completed'
    | 'skipped',
    string
> = {
    draft: 'bg-slate-100 text-slate-700',
    pending: 'bg-amber-100 text-amber-800',
    approved: 'bg-emerald-100 text-emerald-800',
    rejected: 'bg-rose-100 text-rose-800',
    queued: 'bg-slate-100 text-slate-700',
    sent: 'bg-sky-100 text-sky-800',
    delivered: 'bg-emerald-100 text-emerald-800',
    read: 'bg-violet-100 text-violet-800',
    failed: 'bg-rose-100 text-rose-800',
    received: 'bg-teal-100 text-teal-800',
    subscribed: 'bg-emerald-100 text-emerald-800',
    unsubscribed: 'bg-slate-100 text-slate-600',
    sending: 'bg-sky-100 text-sky-800',
    'not sent': 'bg-rose-100 text-rose-800',
    scheduled: 'bg-amber-100 text-amber-800',
    open: 'bg-emerald-100 text-emerald-800',
    closed: 'bg-slate-100 text-slate-600',
    active: 'bg-emerald-100 text-emerald-800',
    paused: 'bg-slate-100 text-slate-600',
    processing: 'bg-sky-100 text-sky-800',
    completed: 'bg-emerald-100 text-emerald-800',
    skipped: 'bg-amber-100 text-amber-800',
};

export function Badge({ status }: { status: keyof typeof statusStyles }) {
    return (
        <span className={`inline-flex rounded-full px-2 py-0.5 text-xs font-medium capitalize ${statusStyles[status]}`}>
            {status}
        </span>
    );
}

export function EmptyState({ title, children }: { title: string; children?: ReactNode }) {
    return (
        <div className="flex flex-col items-center gap-2 px-6 py-12 text-center">
            <p className="text-sm font-medium text-slate-900">{title}</p>
            {children && <div className="text-sm text-slate-500">{children}</div>}
        </div>
    );
}

export function Pagination<T>({ paginator }: { paginator: Paginator<T> }) {
    if (paginator.links.length <= 3) {
        return null;
    }

    return (
        <nav className="flex flex-wrap items-center gap-1">
            {paginator.links.map((link, index) =>
                link.url ? (
                    <Link
                        key={index}
                        href={link.url}
                        preserveScroll
                        className={`rounded-md px-3 py-1.5 text-sm ${link.active ? 'bg-emerald-600 text-white' : 'text-slate-600 hover:bg-slate-100'}`}
                        dangerouslySetInnerHTML={{ __html: link.label }}
                    />
                ) : (
                    <span
                        key={index}
                        className="px-3 py-1.5 text-sm text-slate-400"
                        dangerouslySetInnerHTML={{ __html: link.label }}
                    />
                ),
            )}
        </nav>
    );
}

/** A WhatsApp-style chat bubble that previews how a template will look on the recipient's phone. */
export function MessagePreview({
    media,
    header,
    body,
    footer,
    buttons,
}: {
    media?: ReactNode;
    header?: string | null;
    body: string;
    footer?: string | null;
    buttons?: { text: string }[];
}) {
    return (
        <div className="rounded-xl bg-[#e5ddd5] p-4">
            <div className="max-w-xs space-y-1">
                <div className="rounded-lg rounded-tl-none bg-white p-3 text-sm text-slate-900 shadow-xs">
                    {media && <div className="mb-2">{media}</div>}
                    {header && <p className="mb-1 font-semibold">{header}</p>}
                    <p
                        className="whitespace-pre-wrap"
                        dangerouslySetInnerHTML={{ __html: formatWhatsApp(body || 'Your message body appears here.') }}
                    />
                    {footer && <p className="mt-2 text-xs text-slate-500">{footer}</p>}
                </div>
                {buttons?.map((button, index) => (
                    <div
                        key={index}
                        className="rounded-lg bg-white py-2 text-center text-sm font-medium text-sky-600 shadow-xs"
                    >
                        {button.text || 'Button'}
                    </div>
                ))}
            </div>
        </div>
    );
}

function formatWhatsApp(text: string): string {
    return text
        .replace(/&/g, '&amp;')
        .replace(/</g, '&lt;')
        .replace(/>/g, '&gt;')
        .replace(/```([^`]+)```/g, '<code class="font-mono">$1</code>')
        .replace(/\*([^*\n]+)\*/g, '<strong>$1</strong>')
        .replace(/_([^_\n]+)_/g, '<em>$1</em>')
        .replace(/~([^~\n]+)~/g, '<s>$1</s>');
}

const tagStyles: Record<TagColor, string> = {
    slate: 'bg-slate-100 text-slate-700',
    red: 'bg-red-100 text-red-800',
    amber: 'bg-amber-100 text-amber-800',
    emerald: 'bg-emerald-100 text-emerald-800',
    sky: 'bg-sky-100 text-sky-800',
    indigo: 'bg-indigo-100 text-indigo-800',
    violet: 'bg-violet-100 text-violet-800',
    pink: 'bg-pink-100 text-pink-800',
};

export function TagPill({ tag }: { tag: Pick<Tag, 'name' | 'color'> }) {
    return (
        <span className={`inline-flex rounded-md px-1.5 py-0.5 text-xs font-medium ${tagStyles[tag.color]}`}>
            {tag.name}
        </span>
    );
}

import { useHttp } from '@inertiajs/react';
import { type ChangeEvent, useState } from 'react';

import { useCompany } from '@/hooks/useCompany';
import type { MediaFile, MediaKind } from '@/types/messages';

const accepted: Record<MediaKind, { types: string; hint: string }> = {
    image: { types: '.jpg,.jpeg,.png,.webp', hint: 'JPG, PNG or WebP, up to 5 MB.' },
    video: { types: '.mp4,.3gp', hint: 'MP4 or 3GP, up to 16 MB.' },
    audio: { types: '.mp3,.m4a,.aac,.amr,.ogg', hint: 'MP3, M4A, AAC, AMR or OGG (Opus), up to 16 MB.' },
    document: {
        types: '.pdf,.txt,.doc,.docx,.xls,.xlsx,.ppt,.pptx',
        hint: 'PDF, text, Word, Excel or PowerPoint, up to 100 MB.',
    },
    sticker: { types: '.webp', hint: 'WebP.' },
};

/** The files a page knows by ID: those it was given, and those uploaded since. */
export function useMediaFiles(initial: MediaFile[]) {
    const [uploaded, setUploaded] = useState<MediaFile[]>([]);

    return {
        files: [...uploaded, ...initial],
        remember: (file: MediaFile) => setUploaded((current) => [file, ...current]),
    };
}

export function MediaView({ id, kind, name }: { id: number; kind: MediaKind; name?: string | null }) {
    const { path } = useCompany();
    const url = path(`/media-files/${id}`);

    switch (kind) {
        case 'image':
        case 'sticker':
            return (
                <a href={url} target="_blank" rel="noreferrer">
                    <img
                        src={url}
                        alt={name ?? (kind === 'image' ? 'Photo' : 'Sticker')}
                        className={kind === 'image' ? 'max-h-72 rounded-md object-contain' : 'size-32 object-contain'}
                    />
                </a>
            );
        case 'video':
            return <video src={url} controls preload="metadata" className="max-h-72 w-full rounded-md bg-black" />;
        case 'audio':
            return <audio src={url} controls preload="metadata" className="w-64 max-w-full" />;
        case 'document':
            return (
                <a
                    href={url}
                    className="flex items-center gap-2 rounded-md bg-slate-100 px-3 py-2 font-medium text-slate-800 hover:bg-slate-200"
                >
                    <span aria-hidden>📄</span>
                    <span className="min-w-0 break-words">{name ?? 'Document'}</span>
                </a>
            );
    }
}

export function MediaUpload({
    label,
    kind,
    types,
    hint,
    value,
    files,
    error,
    onUpload,
}: {
    label: string;
    kind: MediaKind;
    types?: string;
    hint?: string;
    value: number | null;
    files: MediaFile[];
    error?: string;
    onUpload: (file: MediaFile) => void;
}) {
    const { path } = useCompany();
    const { post, transform, processing, progress, errors, clearErrors } = useHttp<{ file: File | null }, MediaFile>({
        file: null,
    });
    const [problem, setProblem] = useState<string>();
    const chosen = files.find((file) => file.id === value);
    const message = errors.file ?? problem ?? error;

    async function upload(event: ChangeEvent<HTMLInputElement>) {
        const input = event.target;
        const file = input.files?.[0];
        if (!file) {
            return;
        }
        clearErrors();
        setProblem(undefined);
        transform(() => ({ file }));

        try {
            const saved = await post(path('/media-files'), {
                onHttpException: () => setProblem('The file could not be uploaded. Check its size and try again.'),
                onNetworkError: () => setProblem('The connection was lost. Try again.'),
            });
            if (saved?.kind === kind) {
                onUpload(saved);
            } else if (saved) {
                setProblem(`Choose another file. ${accepted[kind].hint}`);
            }
        } catch {
            // The callbacks and `errors` above already hold what went wrong.
        } finally {
            input.value = '';
        }
    }

    return (
        <label className="block space-y-1.5">
            <span className="text-sm font-medium text-slate-700">{label}</span>
            <input
                type="file"
                accept={types ?? accepted[kind].types}
                disabled={processing}
                onChange={upload}
                className="block w-full text-sm text-slate-600 file:mr-3 file:rounded-lg file:border file:border-solid file:border-slate-300 file:bg-white file:px-3 file:py-1.5 file:text-sm file:font-medium file:text-slate-700 hover:file:bg-slate-50"
            />
            {processing && (
                <span className="block text-xs text-slate-500">
                    Uploading… {Math.round(progress?.percentage ?? 0)}%
                </span>
            )}
            {!processing && value && (
                <span className="block text-xs text-emerald-700">Using {chosen?.name ?? 'the saved file'}</span>
            )}
            {message ? (
                <span className="block text-xs text-rose-600">{message}</span>
            ) : (
                <span className="block text-xs text-slate-500">{hint ?? accepted[kind].hint}</span>
            )}
        </label>
    );
}

import { router, useForm } from '@inertiajs/react';
import { type FormEvent, useState } from 'react';

import { ContentEditor, ContentPreview } from '@/components/content';
import { useMediaFiles } from '@/components/media';
import { Button, Card, Dialog, EmptyState, Field, Input } from '@/components/ui';
import { useCompany } from '@/hooks/useCompany';
import AppLayout from '@/layouts/AppLayout';
import { type MediaFile, type MessageContent, type QuickReply, contentLabels, summarize } from '@/types/messages';

export default function Index({ quick_replies, media }: { quick_replies: QuickReply[]; media: MediaFile[] }) {
    const { company, path } = useCompany();
    const [editing, setEditing] = useState<QuickReply | 'new' | null>(null);

    function destroy(reply: QuickReply) {
        if (confirm(`Delete the quick reply "/${reply.shortcut}"?`)) {
            router.delete(path(`/quick-replies/${reply.id}`), { preserveScroll: true });
        }
    }

    return (
        <AppLayout
            title="Quick replies"
            actions={company.can_manage && <Button onClick={() => setEditing('new')}>New quick reply</Button>}
        >
            <Card>
                <p className="mb-4 text-sm text-slate-500">
                    Save the answers you send often. In the inbox, type <code>/</code> and the shortcut to use one.
                </p>
                {quick_replies.length === 0 ? (
                    <EmptyState title="No quick replies yet">
                        Start with your address, opening hours or price list.
                    </EmptyState>
                ) : (
                    <div className="overflow-x-auto">
                        <table className="w-full text-left text-sm">
                            <thead className="border-b border-slate-200 text-xs text-slate-500 uppercase">
                                <tr>
                                    <th className="py-2 pr-4 font-medium">Shortcut</th>
                                    <th className="py-2 pr-4 font-medium">Type</th>
                                    <th className="py-2 pr-4 font-medium">Message</th>
                                    <th className="py-2" />
                                </tr>
                            </thead>
                            <tbody className="divide-y divide-slate-100">
                                {quick_replies.map((reply) => (
                                    <tr key={reply.id}>
                                        <td className="py-2.5 pr-4 font-medium whitespace-nowrap">/{reply.shortcut}</td>
                                        <td className="py-2.5 pr-4 whitespace-nowrap">
                                            {contentLabels[reply.content.type]}
                                        </td>
                                        <td className="max-w-md truncate py-2.5 pr-4 text-slate-600">
                                            {summarize(reply.content)}
                                        </td>
                                        <td className="py-2.5 text-right whitespace-nowrap">
                                            {company.can_manage && (
                                                <>
                                                    <button
                                                        onClick={() => setEditing(reply)}
                                                        className="text-emerald-700 hover:underline"
                                                    >
                                                        Edit
                                                    </button>
                                                    <button
                                                        onClick={() => destroy(reply)}
                                                        className="ml-4 text-rose-600 hover:underline"
                                                    >
                                                        Delete
                                                    </button>
                                                </>
                                            )}
                                        </td>
                                    </tr>
                                ))}
                            </tbody>
                        </table>
                    </div>
                )}
            </Card>

            {editing && (
                <QuickReplyDialog
                    reply={editing === 'new' ? null : editing}
                    media={media}
                    onClose={() => setEditing(null)}
                />
            )}
        </AppLayout>
    );
}

function QuickReplyDialog({
    reply,
    media,
    onClose,
}: {
    reply: QuickReply | null;
    media: MediaFile[];
    onClose: () => void;
}) {
    const { path } = useCompany();
    const { files, remember } = useMediaFiles(media);
    const { data, setData, post, put, processing, errors } = useForm({
        shortcut: reply?.shortcut ?? '',
        content: reply?.content ?? ({ type: 'text', body: '' } as MessageContent),
    });

    function submit(event: FormEvent) {
        event.preventDefault();
        const options = { preserveScroll: true, onSuccess: onClose };
        if (reply) {
            put(path(`/quick-replies/${reply.id}`), options);
        } else {
            post(path('/quick-replies'), options);
        }
    }

    return (
        <Dialog title={reply ? 'Edit quick reply' : 'New quick reply'} wide onClose={onClose}>
            <form onSubmit={submit} className="space-y-5">
                <div className="grid gap-6 md:grid-cols-2">
                    <div className="space-y-4">
                        <Field
                            label="Shortcut"
                            error={errors.shortcut}
                            hint="Letters, numbers, dashes and underscores."
                        >
                            <Input
                                value={data.shortcut}
                                maxLength={30}
                                placeholder="hours"
                                onChange={(event) =>
                                    setData(
                                        'shortcut',
                                        event.target.value.toLowerCase().replace(/^\//, '').replace(/\s+/g, '-'),
                                    )
                                }
                            />
                        </Field>
                        <ContentEditor
                            value={data.content}
                            onChange={(content) => setData('content', content)}
                            errors={errors as Record<string, string | undefined>}
                            files={files}
                            onUpload={remember}
                        />
                    </div>
                    <ContentPreview content={data.content} files={files} />
                </div>
                <div className="flex justify-end gap-2">
                    <Button type="button" variant="secondary" onClick={onClose}>
                        Cancel
                    </Button>
                    <Button type="submit" disabled={processing}>
                        Save
                    </Button>
                </div>
            </form>
        </Dialog>
    );
}

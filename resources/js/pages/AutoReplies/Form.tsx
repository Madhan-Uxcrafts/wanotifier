import { useForm } from '@inertiajs/react';
import type { FormEvent } from 'react';

import { Button, Card, Field, Input, LinkButton, MessagePreview, Select, Textarea } from '@/components/ui';
import { useCompany } from '@/hooks/useCompany';
import AppLayout from '@/layouts/AppLayout';
import type { AutoReply, MatchType } from '@/types';

export default function Form({ auto_reply }: { auto_reply: AutoReply | null }) {
    const { path } = useCompany();
    const { data, setData, post, put, processing, errors } = useForm({
        keyword: auto_reply?.keyword ?? '',
        match_type: auto_reply?.match_type ?? ('contains' as MatchType),
        reply: auto_reply?.reply ?? '',
        active: auto_reply?.active ?? true,
    });

    function submit(event: FormEvent) {
        event.preventDefault();
        if (auto_reply) {
            put(path(`/auto-replies/${auto_reply.id}`));
        } else {
            post(path('/auto-replies'));
        }
    }

    return (
        <AppLayout title={auto_reply ? 'Edit auto-reply' : 'New auto-reply'}>
            <form onSubmit={submit} className="grid gap-6 lg:grid-cols-5">
                <div className="lg:col-span-3">
                    <Card>
                        <div className="space-y-5">
                            <div className="grid gap-4 sm:grid-cols-3">
                                <Field label="When a message" error={errors.match_type}>
                                    <Select
                                        value={data.match_type}
                                        onChange={(event) => setData('match_type', event.target.value as MatchType)}
                                    >
                                        <option value="contains">contains</option>
                                        <option value="exact">is exactly</option>
                                    </Select>
                                </Field>
                                <div className="sm:col-span-2">
                                    <Field
                                        label="Keyword"
                                        error={errors.keyword}
                                        hint="Upper and lower case are treated the same."
                                    >
                                        <Input
                                            value={data.keyword}
                                            placeholder="price"
                                            onChange={(event) => setData('keyword', event.target.value)}
                                        />
                                    </Field>
                                </div>
                            </div>

                            <Field
                                label="Reply"
                                error={errors.reply}
                                hint="Supports *bold*, _italic_ and ~strikethrough~."
                            >
                                <Textarea
                                    rows={6}
                                    maxLength={4096}
                                    value={data.reply}
                                    onChange={(event) => setData('reply', event.target.value)}
                                />
                            </Field>

                            <label className="flex items-center gap-2 text-sm text-slate-700">
                                <input
                                    type="checkbox"
                                    checked={data.active}
                                    onChange={(event) => setData('active', event.target.checked)}
                                />
                                Active
                            </label>

                            <div className="flex gap-2">
                                <Button type="submit" disabled={processing}>
                                    {auto_reply ? 'Save changes' : 'Create auto-reply'}
                                </Button>
                                <LinkButton href={path('/auto-replies')} variant="secondary">
                                    Cancel
                                </LinkButton>
                            </div>
                        </div>
                    </Card>
                </div>

                <div className="lg:col-span-2">
                    <Card title="Preview">
                        <MessagePreview body={data.reply} />
                    </Card>
                </div>
            </form>
        </AppLayout>
    );
}

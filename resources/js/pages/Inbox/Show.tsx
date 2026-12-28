import { Link, router, useForm, usePage, usePoll } from '@inertiajs/react';
import { type FormEvent, useEffect, useRef, useState } from 'react';

import { VariableInput } from '@/components/VariableInput';
import { Badge, Button, Card, Field, MessagePreview, Select, TagPill, Textarea } from '@/components/ui';
import { useCompany } from '@/hooks/useCompany';
import AppLayout from '@/layouts/AppLayout';
import {
    type Contact,
    type Conversation,
    type Message,
    type MessageTemplate,
    type SharedProps,
    type Tag,
    type User,
    formatDate,
    renderBody,
    variableCount,
} from '@/types';

interface Props {
    conversation: Conversation;
    contact: Contact;
    tags: Tag[];
    messages: Message[];
    templates: MessageTemplate[];
    users: User[];
    can_send_text: boolean;
}

export default function Show({ conversation, contact, tags, messages, templates, users, can_send_text }: Props) {
    const { path } = useCompany();
    const { auth } = usePage<SharedProps>().props;
    const [mode, setMode] = useState<'text' | 'template'>(can_send_text ? 'text' : 'template');
    const thread = useRef<HTMLDivElement>(null);

    usePoll(5_000, { only: ['conversation', 'messages', 'can_send_text', 'unreadConversations'] });

    useEffect(() => {
        thread.current?.scrollTo({ top: thread.current.scrollHeight });
    }, [messages.length]);

    function updateConversation(changes: Partial<Pick<Conversation, 'status' | 'assigned_user_id'>>) {
        router.put(
            path(`/conversations/${conversation.id}`),
            {
                status: conversation.status,
                assigned_user_id: conversation.assigned_user_id,
                ...changes,
            },
            { preserveScroll: true },
        );
    }

    return (
        <AppLayout
            title={contact.name}
            actions={
                <>
                    <Badge status={conversation.status} />
                    {conversation.status === 'open' ? (
                        <Button variant="secondary" onClick={() => updateConversation({ status: 'closed' })}>
                            Close conversation
                        </Button>
                    ) : (
                        <Button variant="secondary" onClick={() => updateConversation({ status: 'open' })}>
                            Reopen
                        </Button>
                    )}
                </>
            }
        >
            <div className="grid gap-6 lg:grid-cols-3">
                <section className="flex flex-col overflow-hidden rounded-xl border border-slate-200 bg-white shadow-xs lg:col-span-2">
                    <div ref={thread} className="h-[28rem] space-y-2 overflow-y-auto bg-[#efeae2] p-4">
                        {messages.length === 0 && (
                            <p className="py-12 text-center text-sm text-slate-500">
                                No messages yet. Send an approved template to start the conversation.
                            </p>
                        )}
                        {messages.map((message) => (
                            <Bubble key={message.id} message={message} />
                        ))}
                    </div>

                    <div className="border-t border-slate-200 p-4">
                        <div className="mb-3 flex gap-1 text-sm">
                            <button
                                onClick={() => setMode('text')}
                                className={`rounded-md px-3 py-1 font-medium ${mode === 'text' ? 'bg-slate-900 text-white' : 'text-slate-600 hover:bg-slate-100'}`}
                            >
                                Reply
                            </button>
                            <button
                                onClick={() => setMode('template')}
                                className={`rounded-md px-3 py-1 font-medium ${mode === 'template' ? 'bg-slate-900 text-white' : 'text-slate-600 hover:bg-slate-100'}`}
                            >
                                Send template
                            </button>
                        </div>

                        {mode === 'text' ? (
                            <TextReply conversationId={conversation.id} enabled={can_send_text} />
                        ) : (
                            <TemplateReply conversationId={conversation.id} templates={templates} />
                        )}
                    </div>
                </section>

                <div className="space-y-6">
                    <Card title="Contact">
                        <dl className="space-y-3 text-sm">
                            <div>
                                <dt className="text-xs text-slate-500">WhatsApp</dt>
                                <dd className="tabular-nums">+{contact.phone}</dd>
                            </div>
                            {contact.email && (
                                <div>
                                    <dt className="text-xs text-slate-500">Email</dt>
                                    <dd>{contact.email}</dd>
                                </div>
                            )}
                            <div>
                                <dt className="text-xs text-slate-500">Broadcasts</dt>
                                <dd>
                                    <Badge status={contact.subscribed ? 'subscribed' : 'unsubscribed'} />
                                </dd>
                            </div>
                            <div>
                                <dt className="text-xs text-slate-500">Tags</dt>
                                <dd className="mt-1 flex flex-wrap gap-1">
                                    {tags.length === 0 && <span className="text-slate-400">None</span>}
                                    {tags.map((tag) => (
                                        <TagPill key={tag.id} tag={tag} />
                                    ))}
                                </dd>
                            </div>
                        </dl>
                        <Link
                            href={path(`/contacts/${contact.id}/edit`)}
                            className="mt-4 inline-block text-sm text-emerald-700 hover:underline"
                        >
                            Edit contact and tags
                        </Link>
                    </Card>

                    <Card title="Assignment">
                        <Field label="Handled by">
                            <Select
                                value={conversation.assigned_user_id ?? ''}
                                onChange={(event) =>
                                    updateConversation({
                                        assigned_user_id: event.target.value ? Number(event.target.value) : null,
                                    })
                                }
                            >
                                <option value="">Unassigned</option>
                                {users.map((user) => (
                                    <option key={user.id} value={user.id}>
                                        {user.id === auth.user?.id ? `${user.name} (you)` : user.name}
                                    </option>
                                ))}
                            </Select>
                        </Field>
                        {conversation.assigned_user_id !== auth.user?.id && auth.user && (
                            <button
                                onClick={() => updateConversation({ assigned_user_id: auth.user!.id })}
                                className="mt-3 text-sm text-emerald-700 hover:underline"
                            >
                                Assign to me
                            </button>
                        )}
                    </Card>
                </div>
            </div>
        </AppLayout>
    );
}

function Bubble({ message }: { message: Message }) {
    const outbound = message.direction === 'outbound';

    return (
        <div className={`flex ${outbound ? 'justify-end' : 'justify-start'}`}>
            <div
                className={`max-w-[75%] rounded-lg px-3 py-2 text-sm shadow-xs ${outbound ? 'rounded-tr-none bg-[#d9fdd3]' : 'rounded-tl-none bg-white'}`}
            >
                <p className="whitespace-pre-wrap text-slate-900">{message.body}</p>
                <p className="mt-1 flex items-center justify-end gap-2 text-[11px] text-slate-500">
                    {outbound && (
                        <span>
                            {message.user
                                ? message.user.name
                                : message.message_template_id
                                  ? 'Broadcast'
                                  : 'Auto-reply'}
                        </span>
                    )}
                    <span title={formatDate(message.created_at)}>
                        {new Date(message.created_at).toLocaleString([], {
                            day: 'numeric',
                            month: 'short',
                            hour: 'numeric',
                            minute: '2-digit',
                        })}
                    </span>
                    {outbound && <span className="capitalize">{message.status}</span>}
                </p>
                {message.error && <p className="mt-1 text-xs text-rose-600">{message.error}</p>}
            </div>
        </div>
    );
}

function TextReply({ conversationId, enabled }: { conversationId: number; enabled: boolean }) {
    const { path } = useCompany();
    const { data, setData, post, processing, errors, reset } = useForm({ body: '' });

    function submit(event: FormEvent) {
        event.preventDefault();
        post(path(`/conversations/${conversationId}/replies`), { preserveScroll: true, onSuccess: () => reset() });
    }

    if (!enabled) {
        return (
            <p className="rounded-lg bg-amber-50 px-3 py-2 text-sm text-amber-900">
                This contact hasn't written in the last 24 hours, so WhatsApp only allows an approved template. Use
                "Send template" to restart the conversation.
            </p>
        );
    }

    return (
        <form onSubmit={submit} className="space-y-2">
            <Textarea
                rows={3}
                placeholder="Type a reply…"
                value={data.body}
                onChange={(event) => setData('body', event.target.value)}
                onKeyDown={(event) => {
                    if (event.key === 'Enter' && (event.metaKey || event.ctrlKey)) {
                        submit(event);
                    }
                }}
            />
            {errors.body && <p className="text-xs text-rose-600">{errors.body}</p>}
            <div className="flex items-center justify-between">
                <span className="text-xs text-slate-500">Ctrl + Enter to send</span>
                <Button type="submit" disabled={processing || !data.body.trim()}>
                    Send
                </Button>
            </div>
        </form>
    );
}

function TemplateReply({ conversationId, templates }: { conversationId: number; templates: MessageTemplate[] }) {
    const { path } = useCompany();
    const { attribute_names } = usePage<{ attribute_names: string[] }>().props;
    const { data, setData, post, processing, errors, reset } = useForm({
        message_template_id: null as number | null,
        body_params: [] as string[],
    });
    const template = templates.find((item) => item.id === data.message_template_id);

    function choose(id: string) {
        const next = templates.find((item) => item.id === Number(id));
        setData({
            message_template_id: next?.id ?? null,
            body_params: Array.from({ length: next ? variableCount(next.body) : 0 }, () => ''),
        });
    }

    function submit(event: FormEvent) {
        event.preventDefault();
        post(path(`/conversations/${conversationId}/replies`), { preserveScroll: true, onSuccess: () => reset() });
    }

    if (templates.length === 0) {
        return <p className="text-sm text-slate-500">No approved templates yet. Create one under Templates.</p>;
    }

    return (
        <form onSubmit={submit} className="grid gap-4 md:grid-cols-2">
            <div className="space-y-3">
                <Field label="Template" error={errors.message_template_id}>
                    <Select value={data.message_template_id ?? ''} onChange={(event) => choose(event.target.value)}>
                        <option value="">Choose a template</option>
                        {templates.map((item) => (
                            <option key={item.id} value={item.id}>
                                {item.name} ({item.language})
                            </option>
                        ))}
                    </Select>
                </Field>
                {data.body_params.map((value, index) => (
                    <VariableInput
                        key={index}
                        label={`Variable {{${index + 1}}}`}
                        attributes={attribute_names}
                        value={value}
                        onChange={(changed) =>
                            setData(
                                'body_params',
                                data.body_params.map((item, position) => (position === index ? changed : item)),
                            )
                        }
                    />
                ))}
                {errors.body_params && <p className="text-xs text-rose-600">{errors.body_params}</p>}
                <Button type="submit" disabled={processing || !template}>
                    Send template
                </Button>
            </div>
            {template && (
                <MessagePreview
                    header={template.header_text}
                    body={renderBody(template.body, data.body_params)}
                    footer={template.footer}
                    buttons={template.buttons}
                />
            )}
        </form>
    );
}

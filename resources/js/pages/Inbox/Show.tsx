import { Link, router, useForm, usePage, usePoll } from '@inertiajs/react';
import { type FormEvent, type KeyboardEvent, useEffect, useRef, useState } from 'react';

import { ContentEditor, ContentPreview, contentButtons } from '@/components/content';
import { whatsAppHandle } from '@/components/contacts';
import { MediaView, useMediaFiles } from '@/components/media';
import { BodyVariables, HeaderAndButtonValues, TemplatePreview, startingValues } from '@/components/templates';
import { Badge, Button, Card, Field, Select, TagPill, Textarea } from '@/components/ui';
import { useCompany } from '@/hooks/useCompany';
import AppLayout from '@/layouts/AppLayout';
import {
    type Contact,
    type Conversation,
    type ConversationAssignment,
    type Message,
    type MessageTemplate,
    type SharedProps,
    type Tag,
    type Team,
    type User,
    describeAssignment,
    formatDate,
    formatTime,
} from '@/types';
import {
    type MediaFile,
    type MessageContent,
    type QuickReply,
    type ReceivedContent,
    matchQuickReplies,
    summarize,
} from '@/types/messages';

interface Props {
    conversation: Conversation;
    contact: Contact;
    tags: Tag[];
    messages: Message[];
    assignments: ConversationAssignment[];
    media: MediaFile[];
    quick_replies: QuickReply[];
    templates: MessageTemplate[];
    users: User[];
    teams: Team[];
    can_send_text: boolean;
    answering_bot: string | null;
}

export default function Show({
    conversation,
    contact,
    tags,
    messages,
    assignments,
    media,
    quick_replies,
    templates,
    users,
    teams,
    can_send_text,
    answering_bot,
}: Props) {
    const { path } = useCompany();
    const { auth } = usePage<SharedProps>().props;
    const [mode, setMode] = useState<'text' | 'template'>(can_send_text ? 'text' : 'template');
    const thread = useRef<HTMLDivElement>(null);

    usePoll(5_000, {
        only: [
            'conversation',
            'messages',
            'assignments',
            'media',
            'can_send_text',
            'answering_bot',
            'unreadConversations',
        ],
    });

    useEffect(() => {
        thread.current?.scrollTo({ top: thread.current.scrollHeight });
    }, [messages.length]);

    function updateConversation(
        changes: Partial<Pick<Conversation, 'status' | 'assigned_user_id' | 'assigned_team_id'>>,
    ) {
        router.put(
            path(`/conversations/${conversation.id}`),
            {
                status: conversation.status,
                assigned_user_id: conversation.assigned_user_id,
                assigned_team_id: conversation.assigned_team_id,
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
                    <BotNotice conversation={conversation} bot={answering_bot} />
                    <div ref={thread} className="h-[28rem] space-y-2 overflow-y-auto bg-[#efeae2] p-4">
                        {messages.length === 0 && (
                            <p className="py-12 text-center text-sm text-slate-500">
                                No messages yet. Send an approved template to start the conversation.
                            </p>
                        )}
                        {timeline(messages, assignments).map((item) =>
                            'direction' in item ? (
                                <Bubble key={`message-${item.id}`} message={item} media={media} />
                            ) : (
                                <p
                                    key={`assignment-${item.id}`}
                                    title={formatDate(item.created_at)}
                                    className="py-1 text-center text-xs text-slate-600"
                                >
                                    {describeAssignment(item)}, {formatTime(item.created_at)}
                                </p>
                            ),
                        )}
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
                            <ContentReply
                                conversationId={conversation.id}
                                enabled={can_send_text}
                                media={media}
                                quickReplies={quick_replies}
                            />
                        ) : (
                            <TemplateReply conversationId={conversation.id} templates={templates} media={media} />
                        )}
                    </div>
                </section>

                <div className="space-y-6">
                    <Card title="Contact">
                        <dl className="space-y-3 text-sm">
                            <div>
                                <dt className="text-xs text-slate-500">WhatsApp</dt>
                                <dd className="tabular-nums">{whatsAppHandle(contact)}</dd>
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
                        {teams.length > 0 && (
                            <div className="mb-3">
                                <Field label="Team">
                                    <Select
                                        value={conversation.assigned_team_id ?? ''}
                                        onChange={(event) =>
                                            updateConversation({
                                                assigned_team_id: Number(event.target.value) || null,
                                            })
                                        }
                                    >
                                        <option value="">No team</option>
                                        {teams.map((team) => (
                                            <option key={team.id} value={team.id}>
                                                {team.name}
                                            </option>
                                        ))}
                                    </Select>
                                </Field>
                            </div>
                        )}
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

/** The messages with the changes of who handles the chat between them. `messages` may leave out the oldest. */
function timeline(messages: Message[], assignments: ConversationAssignment[]): (Message | ConversationAssignment)[] {
    const start = messages.length > 0 ? messages[0].created_at : '';
    const changes = assignments.filter((change) => messages.length < 200 || change.created_at >= start);

    return [...messages, ...changes.reverse()].sort((a, b) => Date.parse(a.created_at) - Date.parse(b.created_at));
}

/** Says that a chatbot is talking to the contact, or that it stays out of this conversation. */
function BotNotice({ conversation, bot }: { conversation: Conversation; bot: string | null }) {
    const { path } = useCompany();
    const url = path(`/conversations/${conversation.id}/takeover`);

    if (!bot && !conversation.bots_paused_at) {
        return null;
    }

    return (
        <div className="flex items-center justify-between gap-3 border-b border-slate-200 bg-sky-50 px-4 py-2 text-sm text-sky-900">
            <p>
                {bot
                    ? `The chatbot “${bot}” is handling this chat.`
                    : 'Chatbots stay out of this chat until it is closed.'}
            </p>
            <button
                onClick={() =>
                    bot ? router.post(url, {}, { preserveScroll: true }) : router.delete(url, { preserveScroll: true })
                }
                className="shrink-0 font-medium underline"
            >
                {bot ? 'Take over' : 'Let chatbots answer'}
            </button>
        </div>
    );
}

function sender(message: Message): string {
    if (message.user) {
        return message.user.name;
    }
    if (message.chatbot_session_id) {
        return 'Chatbot';
    }

    if (message.sequence_step_id) {
        return 'Sequence';
    }

    return message.campaign_id ? 'Broadcast' : 'Auto-reply';
}

function Bubble({ message, media }: { message: Message; media: MediaFile[] }) {
    const outbound = message.direction === 'outbound';

    return (
        <div className={`flex ${outbound ? 'justify-end' : 'justify-start'}`}>
            <div
                className={`max-w-[75%] rounded-lg px-3 py-2 text-sm shadow-xs ${outbound ? 'rounded-tr-none bg-[#d9fdd3]' : 'rounded-tl-none bg-white'}`}
            >
                <BubbleContent message={message} media={media} />
                <p className="mt-1 flex items-center justify-end gap-2 text-[11px] text-slate-500">
                    {outbound && <span>{sender(message)}</span>}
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

function BubbleContent({ message, media }: { message: Message; media: MediaFile[] }) {
    const { content, received, template_header_media_id: headerId } = message;
    const header = media.find((file) => file.id === headerId);

    if (received && received.type !== 'choice') {
        return <Received received={received} media={media} />;
    }
    if (content && 'media_id' in content) {
        const file = media.find((item) => item.id === content.media_id);

        return (
            <div className="space-y-2">
                {file && <MediaView id={file.id} kind={file.kind} name={file.name} />}
                {'caption' in content && content.caption && <Words text={content.caption} />}
            </div>
        );
    }

    return (
        <>
            {header && (
                <div className="mb-2">
                    <MediaView id={header.id} kind={header.kind} name={header.name} />
                </div>
            )}
            {content && 'header' in content && content.header && <p className="mb-1 font-semibold">{content.header}</p>}
            <Words text={message.body} />
            {content && 'footer' in content && content.footer && (
                <p className="mt-1 text-xs text-slate-500">{content.footer}</p>
            )}
            {content?.type === 'list' && (
                <ul className="mt-2 list-inside list-disc text-xs text-slate-600">
                    {content.sections.flatMap((section) =>
                        section.rows.map((row) => <li key={row.id}>{row.title}</li>),
                    )}
                </ul>
            )}
            {content &&
                contentButtons(content).map((button, index) => (
                    <p
                        key={index}
                        className="mt-1 border-t border-slate-900/10 pt-1 text-center font-medium text-sky-700"
                    >
                        {button.text}
                    </p>
                ))}
        </>
    );
}

function Received({ received, media }: { received: Exclude<ReceivedContent, { type: 'choice' }>; media: MediaFile[] }) {
    switch (received.type) {
        case 'media': {
            const file = media.find((item) => item.id === received.media_id);

            return (
                <div className="space-y-2">
                    {file ? (
                        <MediaView id={file.id} kind={file.kind} name={file.name} />
                    ) : (
                        <p className="text-slate-500">
                            {received.failed
                                ? `This ${received.kind} couldn't be downloaded. Ask the contact to send it again.`
                                : `Downloading ${received.kind}…`}
                        </p>
                    )}
                    {received.caption && <Words text={received.caption} />}
                </div>
            );
        }
        case 'location':
            return (
                <div>
                    <p className="font-medium">{received.name ?? 'Location'}</p>
                    {received.address && <p className="text-slate-600">{received.address}</p>}
                    <a
                        href={`https://www.google.com/maps/search/?api=1&query=${received.latitude},${received.longitude}`}
                        target="_blank"
                        rel="noreferrer"
                        className="text-emerald-700 hover:underline"
                    >
                        Open in Maps
                    </a>
                </div>
            );
        case 'contacts':
            return (
                <ul className="space-y-2">
                    {received.contacts.map((card, index) => (
                        <li key={index}>
                            <p className="font-medium">{card.name}</p>
                            {card.organization && <p className="text-slate-600">{card.organization}</p>}
                            {[...card.phones, ...card.emails].map((detail) => (
                                <p key={detail} className="text-slate-600">
                                    {detail}
                                </p>
                            ))}
                        </li>
                    ))}
                </ul>
            );
    }
}

function Words({ text }: { text: string }) {
    return <p className="break-words whitespace-pre-wrap text-slate-900">{text}</p>;
}

function ContentReply({
    conversationId,
    enabled,
    media,
    quickReplies,
}: {
    conversationId: number;
    enabled: boolean;
    media: MediaFile[];
    quickReplies: QuickReply[];
}) {
    const { path } = useCompany();
    const { files, remember } = useMediaFiles(media);
    const { data, setData, post, processing, errors, reset, clearErrors } = useForm({
        content: { type: 'text', body: '' } as MessageContent,
    });
    const fieldErrors = errors as Record<string, string | undefined>;
    const { content } = data;

    function submit(event: FormEvent) {
        event.preventDefault();
        post(path(`/conversations/${conversationId}/replies`), { preserveScroll: true, onSuccess: () => reset() });
    }

    function change(next: MessageContent) {
        clearErrors();
        setData('content', next);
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
        <form onSubmit={submit} className="space-y-3">
            <div className={content.type === 'text' ? '' : 'grid gap-4 md:grid-cols-2'}>
                <ContentEditor
                    value={content}
                    onChange={change}
                    errors={fieldErrors}
                    files={files}
                    onUpload={remember}
                    textField={
                        content.type === 'text' && (
                            <TextWithQuickReplies
                                text={content.body}
                                error={fieldErrors['content.body']}
                                quickReplies={quickReplies}
                                onChange={(body) => change({ type: 'text', body })}
                                onChoose={change}
                                onSend={submit}
                            />
                        )
                    }
                />
                {content.type !== 'text' && <ContentPreview content={content} files={files} />}
            </div>
            {fieldErrors.body && <p className="text-xs text-rose-600">{fieldErrors.body}</p>}
            <div className="flex items-center justify-between">
                <span className="text-xs text-slate-500">
                    {content.type === 'text' && 'Type / for quick replies. Ctrl + Enter to send.'}
                </span>
                <Button type="submit" disabled={processing || (content.type === 'text' && !content.body.trim())}>
                    Send
                </Button>
            </div>
        </form>
    );
}

function TextWithQuickReplies({
    text,
    error,
    quickReplies,
    onChange,
    onChoose,
    onSend,
}: {
    text: string;
    error?: string;
    quickReplies: QuickReply[];
    onChange: (text: string) => void;
    onChoose: (content: MessageContent) => void;
    onSend: (event: KeyboardEvent) => void;
}) {
    const [highlighted, setHighlighted] = useState(0);
    const [dismissed, setDismissed] = useState(false);
    const matches = dismissed ? null : matchQuickReplies(quickReplies, text);

    function onKeyDown(event: KeyboardEvent) {
        if (event.key === 'Enter' && (event.metaKey || event.ctrlKey)) {
            onSend(event);
            return;
        }
        if (!matches) {
            return;
        }
        if (event.key === 'Escape') {
            setDismissed(true);
        } else if (matches.length > 0 && (event.key === 'ArrowDown' || event.key === 'ArrowUp')) {
            event.preventDefault();
            const step = event.key === 'ArrowDown' ? 1 : -1;
            setHighlighted((highlighted + step + matches.length) % matches.length);
        } else if (matches[highlighted] && (event.key === 'Enter' || event.key === 'Tab')) {
            event.preventDefault();
            onChoose(matches[highlighted].content);
        }
    }

    return (
        <div className="relative">
            {matches && (
                <div className="absolute inset-x-0 bottom-full z-10 mb-1 max-h-56 overflow-y-auto rounded-lg border border-slate-200 bg-white py-1 text-sm shadow-lg">
                    {matches.length === 0 && (
                        <p className="px-3 py-2 text-slate-500">
                            {quickReplies.length === 0 ? 'No quick replies saved yet.' : 'No quick reply matches.'}
                        </p>
                    )}
                    <ul id="quick-replies" role="listbox" aria-label="Quick replies">
                        {matches.map((reply, index) => (
                            <li
                                key={reply.id}
                                id={`quick-reply-${reply.id}`}
                                role="option"
                                aria-selected={index === highlighted}
                                onMouseEnter={() => setHighlighted(index)}
                                onMouseDown={(event) => {
                                    event.preventDefault();
                                    onChoose(reply.content);
                                }}
                                className={`flex cursor-pointer gap-3 px-3 py-1.5 ${index === highlighted ? 'bg-emerald-50' : ''}`}
                            >
                                <span className="font-medium whitespace-nowrap">/{reply.shortcut}</span>
                                <span className="truncate text-slate-500">{summarize(reply.content)}</span>
                            </li>
                        ))}
                    </ul>
                </div>
            )}
            <Textarea
                rows={3}
                aria-label="Message"
                aria-controls={matches ? 'quick-replies' : undefined}
                aria-activedescendant={matches?.[highlighted] && `quick-reply-${matches[highlighted].id}`}
                placeholder="Type a reply…"
                value={text}
                onChange={(event) => {
                    setHighlighted(0);
                    setDismissed(false);
                    onChange(event.target.value);
                }}
                onKeyDown={onKeyDown}
            />
            {error && <p className="mt-1 text-xs text-rose-600">{error}</p>}
        </div>
    );
}

function TemplateReply({
    conversationId,
    templates,
    media,
}: {
    conversationId: number;
    templates: MessageTemplate[];
    media: MediaFile[];
}) {
    const { files, remember } = useMediaFiles(media);
    const { path } = useCompany();
    const { attribute_names } = usePage<{ attribute_names: string[] }>().props;
    const { data, setData, post, processing, errors, reset } = useForm({
        message_template_id: null as number | null,
        ...startingValues(undefined),
    });
    const fieldErrors = errors as Record<string, string | undefined>;
    const template = templates.find((item) => item.id === data.message_template_id);

    function choose(id: string) {
        const next = templates.find((item) => item.id === Number(id));
        setData({ message_template_id: next?.id ?? null, ...startingValues(next) });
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
                <BodyVariables
                    attributes={attribute_names}
                    values={data}
                    errors={fieldErrors}
                    onChange={(changes) => setData((current) => ({ ...current, ...changes }))}
                />
                {template && (
                    <HeaderAndButtonValues
                        template={template}
                        values={data}
                        errors={fieldErrors}
                        files={files}
                        onUpload={remember}
                        onChange={(changes) => setData((current) => ({ ...current, ...changes }))}
                    />
                )}
                <Button type="submit" disabled={processing || !template}>
                    Send template
                </Button>
            </div>
            {template && <TemplatePreview template={template} values={data} files={files} />}
        </form>
    );
}

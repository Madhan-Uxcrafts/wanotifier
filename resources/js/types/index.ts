import type { MediaKind, MessageContent, ReceivedContent, TemplateValues } from './messages';

export type Role = 'owner' | 'admin' | 'agent';

export interface User {
    id: number;
    name: string;
    email: string;
}

export interface Company {
    name: string;
    slug: string;
}

export interface CurrentCompany extends Company {
    can_manage: boolean;
    is_owner: boolean;
}

export interface SharedProps {
    name: string;
    auth: { user: User | null; is_super_admin: boolean };
    company: CurrentCompany | null;
    companies: Company[];
    whatsappConnected: boolean;
    unreadConversations: number;
    [key: string]: unknown;
}

export interface ContactList {
    id: number;
    name: string;
    is_default: boolean;
    contacts_count?: number;
    created_at: string;
}

export interface ContactAttribute {
    id: number;
    name: string;
    value: string;
}

export interface Contact {
    id: number;
    name: string;
    /** Null for people with a username who keep their number private. */
    phone: string | null;
    wa_user_id: string | null;
    username: string | null;
    email: string | null;
    last_name: string | null;
    subscribed: boolean;
    saved: boolean;
    picture_path: string | null;
    created_at: string;
    updated_at: string;
    contact_lists?: ContactList[];
    tags?: Tag[];
    custom_attributes?: ContactAttribute[];
    latest_message?: Message | null;
    messages?: Message[];
}

export type TemplateCategory = 'marketing' | 'utility' | 'authentication';
export type TemplateStatus = 'draft' | 'pending' | 'approved' | 'rejected';
export type ButtonKind = 'quick_reply' | 'url' | 'phone_number' | 'copy_code';

export interface TemplateButton {
    kind: ButtonKind;
    text: string;
    value: string | null;
    example: string | null;
}

export interface MessageTemplate {
    id: number;
    name: string;
    category: TemplateCategory;
    language: string;
    header_text: string | null;
    header_media_kind: MediaKind | null;
    header_media_id: number | null;
    body: string;
    footer: string | null;
    buttons: TemplateButton[];
    status: TemplateStatus;
    rejection_reason: string | null;
    created_at: string;
    updated_at: string;
}

export type MessageStatus = 'queued' | 'sent' | 'delivered' | 'read' | 'failed' | 'received';

export interface Message {
    id: number;
    direction: 'outbound' | 'inbound';
    body: string;
    content: MessageContent | null;
    received: ReceivedContent | null;
    template_header_media_id: number | null;
    campaign_id: number | null;
    chatbot_session_id: number | null;
    sequence_step_id: number | null;
    status: MessageStatus;
    error: string | null;
    attempts: number;
    retry_at: string | null;
    past_failures: { failed_at: string; error: string | null }[];
    created_at: string;
    contact?: Contact;
    message_template_id: number | null;
    user_id: number | null;
    user?: User | null;
}

export interface Campaign {
    id: number;
    title: string;
    message_template_id: number;
    body_params: string[];
    header_media_id: number | null;
    button_params: string[];
    scheduled_at: string | null;
    launched_at: string | null;
    launch_error: string | null;
    retry_waits: number[];
    sent_tag_id: number | null;
    delivered_tag_id: number | null;
    read_tag_id: number | null;
    failed_tag_id: number | null;
    unsubscribe_unreachable: boolean;
    summary_after_hours: number | null;
    summary_sent_at: string | null;
    created_at: string;
    message_template?: MessageTemplate;
    messages_count?: number;
}

export interface Paginator<T> {
    data: T[];
    links: { url: string | null; label: string; active: boolean }[];
    total: number;
    from: number | null;
    to: number | null;
}

export function variableCount(body: string): number {
    let count = 0;
    while (body.includes(`{{${count + 1}}}`)) {
        count++;
    }
    return count;
}

export function renderBody(body: string, params: string[]): string {
    return params.reduce(
        (text, value, index) => text.replaceAll(`{{${index + 1}}}`, value || `{{${index + 1}}}`),
        body,
    );
}

export function formatDate(value: string | null): string {
    return value ? new Date(value).toLocaleString() : '—';
}

/** A moment on a company's own clock, wherever the person looking at it is. */
export function formatInTimezone(value: string, timezone: string): string {
    return new Date(value).toLocaleString([], {
        timeZone: timezone,
        dateStyle: 'medium',
        timeStyle: 'short',
    });
}

export type CampaignState = 'draft' | 'scheduled' | 'not sent' | 'sent';

export function campaignState(campaign: Campaign): CampaignState {
    if (campaign.launched_at) {
        return 'sent';
    }
    if (campaign.launch_error) {
        return 'not sent';
    }

    return campaign.scheduled_at ? 'scheduled' : 'draft';
}

export type TagColor = 'slate' | 'red' | 'amber' | 'emerald' | 'sky' | 'indigo' | 'violet' | 'pink';

export interface Tag {
    id: number;
    name: string;
    color: TagColor;
    contacts_count?: number;
}

export type ConversationStatus = 'open' | 'closed';

export interface Conversation {
    id: number;
    contact_id: number;
    assigned_user_id: number | null;
    assigned_team_id: number | null;
    status: ConversationStatus;
    unread: boolean;
    last_message_at: string;
    last_inbound_at: string | null;
    bots_paused_at: string | null;
    contact?: Contact;
    assigned_user?: User | null;
    assigned_team?: Team | null;
}

export interface Team {
    id: number;
    name: string;
    users?: User[];
    users_count?: number;
}

/** One change of who handles a chat. */
export interface ConversationAssignment {
    id: number;
    automatic: boolean;
    created_at: string;
    user: User | null;
    from_user: User | null;
    to_user: User | null;
    from_team: Team | null;
    to_team: Team | null;
}

/** What a chat shows between its messages, such as "Priya gave this chat to Ravi". */
export function describeAssignment(change: ConversationAssignment): string {
    const { user, from_user, to_user, from_team, to_team } = change;
    const team = to_team && to_team.id !== from_team?.id ? to_team.name : null;
    const person = to_user && to_user.id !== from_user?.id ? to_user : null;

    if (person) {
        const from = team ? ` in ${team}` : '';
        if (change.automatic) {
            return `Given to ${person.name}${from} automatically`;
        }
        return person.id === user?.id
            ? `${person.name} took this chat${from}`
            : `${user?.name ?? 'Someone'} gave this chat to ${person.name}${from}`;
    }

    const what = team
        ? `gave this chat to the ${team} team`
        : from_user && !to_user
          ? `took this chat off ${from_user.id === user?.id ? 'their own list' : from_user.name}`
          : 'took this chat off its team';

    return change.automatic ? `Automatically ${what}` : `${user?.name ?? 'Someone'} ${what}`;
}

export function formatDuration(seconds: number | null): string {
    if (seconds === null) {
        return '—';
    }
    if (seconds < 60) {
        return `${seconds} s`;
    }
    const minutes = Math.round(seconds / 60);
    if (minutes < 60) {
        return `${minutes} min`;
    }
    const hours = Math.floor(minutes / 60);

    return hours < 48 ? `${hours} h ${minutes % 60} min` : `${Math.round(hours / 24)} days`;
}

export type MatchType = 'exact' | 'contains';

export interface AutoReply {
    id: number;
    keywords: string[];
    match_type: MatchType;
    content: MessageContent | null;
    message_template_id: number | null;
    template_values: TemplateValues | null;
    active: boolean;
    runs_count?: number;
    message_template?: MessageTemplate | null;
}

export interface AutoReplyRun {
    id: number;
    error: string | null;
    created_at: string;
    contact?: Contact | null;
}

export function formatTime(value: string): string {
    const date = new Date(value);
    const today = new Date();

    return date.toDateString() === today.toDateString()
        ? date.toLocaleTimeString([], { hour: 'numeric', minute: '2-digit' })
        : date.toLocaleDateString([], { day: 'numeric', month: 'short' });
}

export function formatDay(value: string): string {
    return new Date(value).toLocaleDateString('en-GB', { day: 'numeric', month: 'short', year: 'numeric' });
}

export type SegmentField = 'list' | 'tag' | 'attribute';
export type SegmentOperator = 'equals' | 'not_equals' | 'contains' | 'starts_with' | 'ends_with';

export interface SegmentCondition {
    field: SegmentField;
    attribute: string | null;
    operator: SegmentOperator;
    value: string;
}

export interface SegmentGroup {
    conditions: SegmentCondition[];
}

export interface SmartSegment {
    id: number;
    name: string;
    filters: SegmentGroup[];
    created_at: string;
    updated_at: string;
}

export interface ContactImport {
    id: number;
    columns: { name: string; sample: string }[];
    status: 'draft' | 'queued' | 'processing' | 'completed' | 'failed';
    processed: number;
    skipped: number;
    total: number;
    started_at: string | null;
    finished_at: string | null;
}

export interface ApiKey {
    id: number;
    name: string;
    last_four: string;
    last_used_at: string | null;
    created_at: string;
}

export type TriggerAudience = 'request' | 'contact' | 'list';
export type TriggerMapping = Record<'recipients' | 'phone' | 'name' | 'lists' | 'tags', string | null>;

export interface TriggerVariable {
    path: string | null;
    fallback: string | null;
}

export interface Trigger {
    id: number;
    title: string;
    message_template_id: number | null;
    active: boolean;
    delay_minutes: number;
    audience: TriggerAudience;
    contact_list_id: number | null;
    mapping: TriggerMapping;
    variables: TriggerVariable[];
    sample: string | null;
    created_at: string;
    message_template?: MessageTemplate | null;
    trigger_requests_count?: number;
}

export interface TriggerRequest {
    id: number;
    idempotency_key: string | null;
    payload: string;
    status: 'queued' | 'skipped' | 'rejected';
    error: string | null;
    queued: number;
    skipped: number;
    results: { phone: string; skipped: string | null }[];
    created_at: string;
}

export type WebhookEvent = 'message.received' | 'message.status' | 'contact.created' | 'contact.updated';

export interface Webhook {
    id: number;
    url: string;
    events: WebhookEvent[];
    active: boolean;
    created_at: string;
}

export interface WebhookDelivery {
    id: number;
    delivery_id: string;
    event: WebhookEvent;
    payload: string;
    status: 'pending' | 'delivered' | 'failed';
    attempts: number;
    response_status: number | null;
    error: string | null;
    last_attempt_at: string | null;
    created_at: string;
}

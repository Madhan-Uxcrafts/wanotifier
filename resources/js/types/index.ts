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
}

export interface SharedProps {
    name: string;
    auth: { user: User | null };
    company: CurrentCompany | null;
    companies: Company[];
    whatsappConfigured: boolean;
    unreadConversations: number;
    [key: string]: unknown;
}

export interface ContactList {
    id: number;
    name: string;
    contacts_count?: number;
    created_at: string;
}

export interface Contact {
    id: number;
    name: string;
    phone: string;
    email: string | null;
    subscribed: boolean;
    created_at: string;
    contact_lists?: ContactList[];
    tags?: Tag[];
    latest_message?: Message | null;
}

export type TemplateCategory = 'marketing' | 'utility' | 'authentication';
export type TemplateStatus = 'draft' | 'pending' | 'approved' | 'rejected';
export type ButtonKind = 'quick_reply' | 'url' | 'phone_number';

export interface TemplateButton {
    kind: ButtonKind;
    text: string;
    value: string | null;
}

export interface MessageTemplate {
    id: number;
    name: string;
    category: TemplateCategory;
    language: string;
    header_text: string | null;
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
    status: MessageStatus;
    error: string | null;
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
    launched_at: string | null;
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
    status: ConversationStatus;
    unread: boolean;
    last_message_at: string;
    last_inbound_at: string | null;
    contact?: Contact;
    assigned_user?: User | null;
}

export type MatchType = 'exact' | 'contains';

export interface AutoReply {
    id: number;
    keyword: string;
    match_type: MatchType;
    reply: string;
    active: boolean;
}

export function formatTime(value: string): string {
    const date = new Date(value);
    const today = new Date();

    return date.toDateString() === today.toDateString()
        ? date.toLocaleTimeString([], { hour: 'numeric', minute: '2-digit' })
        : date.toLocaleDateString([], { day: 'numeric', month: 'short' });
}

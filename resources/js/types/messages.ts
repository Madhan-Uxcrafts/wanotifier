export type MediaKind = 'image' | 'video' | 'audio' | 'document' | 'sticker';

export interface MediaFile {
    id: number;
    kind: MediaKind;
    name: string;
    mime_type: string;
    size: number;
}

export interface ReplyButton {
    id: string;
    title: string;
}

export interface ListRow {
    id: string;
    title: string;
    description: string | null;
}

export interface ListSection {
    title: string;
    rows: ListRow[];
}

interface Frame {
    header: string | null;
    body: string;
    footer: string | null;
}

/** Mirrors `MessageContent` in src/models/message_content.rs. */
export type MessageContent =
    | { type: 'text'; body: string }
    | { type: 'image' | 'video' | 'document'; media_id: number | null; caption: string | null }
    | { type: 'audio'; media_id: number | null }
    | ({ type: 'buttons'; buttons: ReplyButton[] } & Frame)
    | ({ type: 'list'; button: string; sections: ListSection[] } & Frame)
    | ({ type: 'url_button'; button: string; url: string } & Frame)
    | { type: 'location_request'; body: string };

export type ContentType = MessageContent['type'];

export interface ContactCard {
    name: string;
    organization: string | null;
    phones: string[];
    emails: string[];
}

export type ReceivedContent =
    | {
          type: 'media';
          kind: MediaKind;
          name: string | null;
          caption: string | null;
          media_id: number | null;
          failed: boolean;
      }
    | { type: 'location'; latitude: number; longitude: number; name: string | null; address: string | null }
    | { type: 'contacts'; contacts: ContactCard[] }
    | { type: 'choice'; id: string; title: string };

export interface TemplateValues {
    header_media_id: number | null;
    body_params: string[];
    button_params: string[];
}

export interface QuickReply {
    id: number;
    shortcut: string;
    content: MessageContent;
}

export const contentLabels: Record<ContentType, string> = {
    text: 'Text',
    image: 'Photo',
    video: 'Video',
    audio: 'Audio',
    document: 'Document',
    buttons: 'Reply buttons',
    list: 'List of options',
    url_button: 'Website button',
    location_request: 'Ask for location',
};

/** An empty message of another type that keeps the words already written. */
export function changeType(content: MessageContent, type: ContentType): MessageContent {
    const words = 'body' in content ? content.body : 'caption' in content ? (content.caption ?? '') : '';
    const frame = {
        header: 'header' in content ? content.header : null,
        body: words,
        footer: 'footer' in content ? content.footer : null,
    };

    switch (type) {
        case 'text':
        case 'location_request':
            return { type, body: words };
        case 'image':
        case 'video':
        case 'document':
            return { type, media_id: null, caption: words || null };
        case 'audio':
            return { type, media_id: null };
        case 'buttons':
            return { type, ...frame, buttons: [{ id: '', title: '' }] };
        case 'list':
            return {
                type,
                ...frame,
                button: '',
                sections: [{ title: '', rows: [{ id: '', title: '', description: null }] }],
            };
        case 'url_button':
            return { type, ...frame, button: '', url: '' };
    }
}

/** One readable line, for tables and pickers. */
export function summarize(content: MessageContent): string {
    if ('body' in content) {
        return content.body;
    }
    const caption = 'caption' in content ? content.caption : null;

    return caption ? `${contentLabels[content.type]}: ${caption}` : contentLabels[content.type];
}

/** The quick replies to offer while `text` is a slash and the start of a shortcut, or `null` when it isn't. */
export function matchQuickReplies(replies: QuickReply[], text: string): QuickReply[] | null {
    const typed = /^\/(\S*)$/.exec(text)?.[1].toLowerCase();
    if (typed === undefined) {
        return null;
    }
    const starting = replies.filter((reply) => reply.shortcut.startsWith(typed));
    const containing = replies.filter(
        (reply) => !starting.includes(reply) && summarize(reply.content).toLowerCase().includes(typed),
    );

    return [...starting, ...containing];
}

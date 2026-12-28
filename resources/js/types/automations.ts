import type { Contact, Message } from './index';
import type { MessageContent } from './messages';

export type AutomationKind = 'greeting' | 'out_of_office' | 'slow_reply' | 'opt_out' | 'opt_in';

/** Times in the company's timezone, such as `09:00`. Closing at `00:00` means the end of the day. */
export interface OpenHours {
    opens_at: string;
    closes_at: string;
}

export interface OfficeHours {
    /** Monday to Sunday. */
    days: OpenHours[][];
    days_off: { date: string; name: string | null }[];
}

export interface Automation {
    id: number;
    kind: AutomationKind;
    active_since: string | null;
    content: MessageContent | null;
    keywords: string[];
    quiet_days: number | null;
    wait_minutes: number | null;
    during_office_hours: boolean;
    office_hours: OfficeHours | null;
}

export interface AutomationRun {
    id: number;
    message_id: number | null;
    created_at: string;
    contact?: Contact | null;
    message?: Message | null;
}

export const automationText: Record<AutomationKind, { name: string; about: string; suggestion: string }> = {
    greeting: {
        name: 'Greeting',
        about: 'Welcomes people the first time they write to you.',
        suggestion: 'Hi, and thanks for writing to us! Tell us what you need and someone will answer you here.',
    },
    out_of_office: {
        name: 'Out of office',
        about: 'Tells people you’re closed, once for each time you close.',
        suggestion: 'We’re closed at the moment. We’ve got your message and will answer once we’re open again.',
    },
    slow_reply: {
        name: 'Slow reply',
        about: 'Lets people know you haven’t forgotten them when nobody on the team has answered yet.',
        suggestion: 'It’s taking us a little longer than usual to answer. We’ll get to your message as soon as we can.',
    },
    opt_out: {
        name: 'Unsubscribe',
        about: 'Takes people off your broadcasts when they send one of your words.',
        suggestion: 'You won’t get any more updates from us. Send START if you change your mind.',
    },
    opt_in: {
        name: 'Re-subscribe',
        about: 'Puts people back on your broadcasts when they send one of your words.',
        suggestion: 'Good to have you back! You’ll get our updates again. Send STOP to end them.',
    },
};

export const weekdays = ['Monday', 'Tuesday', 'Wednesday', 'Thursday', 'Friday', 'Saturday', 'Sunday'];

/** Neighbouring days with the same hours on one line, such as `Mon–Fri 09:00–18:00`. */
export function describeHours({ days }: OfficeHours): string {
    const groups: { from: number; to: number; hours: string }[] = [];
    days.forEach((ranges, day) => {
        const hours = ranges.map((range) => `${clock(range.opens_at)}–${closing(range.closes_at)}`).join(', ');
        const last = groups.at(-1);
        if (last && last.hours === hours) {
            last.to = day;
        } else {
            groups.push({ from: day, to: day, hours });
        }
    });

    return groups
        .filter((group) => group.hours)
        .map(({ from, to, hours }) => {
            const [first, last] = [from, to].map((day) => weekdays[day].slice(0, 3));

            return `${from === to ? first : `${first}–${last}`} ${hours}`;
        })
        .join('; ');
}

/** The server adds seconds, which time fields don't show. */
export function clock(time: string): string {
    return time.slice(0, 5);
}

function closing(time: string): string {
    return clock(time) === '00:00' ? '24:00' : clock(time);
}

/** Adds what was typed, separated by commas, and skips words that are there already in another case. */
export function addWords(words: string[], typed: string): string[] {
    const added = [...words];
    for (const word of typed.split(',').map((item) => item.trim())) {
        if (word && !added.some((known) => known.toLowerCase() === word.toLowerCase())) {
            added.push(word);
        }
    }

    return added;
}

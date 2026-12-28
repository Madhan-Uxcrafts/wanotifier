import type { Contact, ContactList, MessageTemplate, SegmentCondition, Tag } from '@/types';
import type { TemplateValues } from '@/types/messages';

export interface SequenceRules {
    joined_by: 'any' | 'all';
    conditions: SegmentCondition[];
}

export interface Sequence {
    id: number;
    name: string;
    active: boolean;
    start_rules: SequenceRules;
    stop_rules: SequenceRules;
    stop_on_reply: boolean;
    can_rejoin: boolean;
    created_at: string;
    current_steps_count?: number;
}

export type WaitUnit = 'minutes' | 'hours' | 'days';

export interface Timing {
    wait_amount: number;
    wait_unit: WaitUnit;
    weekdays: number[];
    send_from: string | null;
    send_until: string | null;
}

export interface SequenceStep extends Timing {
    id: number;
    message_template_id: number | null;
    template_values: TemplateValues;
    message_template?: MessageTemplate | null;
}

export type EnrollmentStatus = 'active' | 'finished' | 'stopped';
export type StopReason = 'unsubscribed' | 'rule' | 'replied' | 'removed';

export interface SequenceEnrollment {
    id: number;
    status: EnrollmentStatus;
    stop_reason: StopReason | null;
    passed_step_ids: number[];
    next_step_id: number | null;
    next_send_at: string | null;
    created_at: string;
    ended_at: string | null;
    contact?: Contact;
}

export interface StepResults {
    queued: number;
    sent: number;
    delivered: number;
    read: number;
    failed: number;
}

export interface RuleOptions {
    lists: Pick<ContactList, 'id' | 'name'>[];
    tags: Pick<Tag, 'id' | 'name'>[];
}

export const weekdays = ['Mon', 'Tue', 'Wed', 'Thu', 'Fri', 'Sat', 'Sun'];

const comparisons = {
    equals: 'becomes',
    not_equals: 'becomes something other than',
    contains: 'comes to contain',
    starts_with: 'comes to start with',
    ends_with: 'comes to end with',
};

function describeCondition({ field, attribute, operator, value }: SegmentCondition, options: RuleOptions): string {
    if (field === 'attribute') {
        return `${attribute} ${comparisons[operator]} “${value}”`;
    }
    const records = field === 'list' ? options.lists : options.tags;
    const name = records.find((record) => String(record.id) === value)?.name ?? 'deleted';
    const lost = operator === 'not_equals';

    return field === 'list'
        ? `${lost ? 'removed from' : 'added to'} the list “${name}”`
        : `${lost ? 'loses' : 'gets'} the tag “${name}”`;
}

export function describeRules(rules: SequenceRules, options: RuleOptions): string {
    return rules.conditions
        .map((condition) => describeCondition(condition, options))
        .join(rules.joined_by === 'all' ? ' and ' : ' or ');
}

/** When a step goes out, such as “2 days after the previous message, on Mon and Fri, 09:00 to 18:00”. */
export function describeTiming(step: Timing, isFirst: boolean): string {
    const unit = step.wait_amount === 1 ? step.wait_unit.slice(0, -1) : step.wait_unit;
    const since = isFirst ? 'joining' : 'the previous message';
    const parts = [step.wait_amount === 0 ? 'Right after joining' : `${step.wait_amount} ${unit} after ${since}`];

    if (step.weekdays.length > 0 && step.weekdays.length < 7) {
        parts.push(
            `on ${[...step.weekdays]
                .sort((a, b) => a - b)
                .map((day) => weekdays[day - 1])
                .join(', ')}`,
        );
    }
    if (step.send_from || step.send_until) {
        parts.push(`${step.send_from ?? '00:00'} to ${step.send_until ?? 'midnight'}`);
    }

    return parts.join(', ');
}

export function isComplete(rules: SequenceRules): boolean {
    return rules.conditions.every(
        (condition) => condition.value !== '' && (condition.field !== 'attribute' || condition.attribute),
    );
}

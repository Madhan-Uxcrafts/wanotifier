import { Button, Input } from '@/components/ui';
import { formatInTimezone } from '@/types';
import { type OfficeHours, type OpenHours, clock, weekdays } from '@/types/automations';

export default function OfficeHoursEditor({
    value,
    onChange,
    errors,
    timezone,
}: {
    value: OfficeHours;
    onChange: (value: OfficeHours) => void;
    errors: Record<string, string | undefined>;
    timezone: string;
}) {
    const errorUnder = (field: string) =>
        errors[field] ?? Object.entries(errors).find(([name]) => name.startsWith(`${field}.`))?.[1];

    function setDay(day: number, hours: OpenHours[]) {
        onChange({ ...value, days: value.days.map((current, index) => (index === day ? hours : current)) });
    }

    function setDayOff(index: number, changes: Partial<OfficeHours['days_off'][number]>) {
        onChange({
            ...value,
            days_off: value.days_off.map((dayOff, position) =>
                position === index ? { ...dayOff, ...changes } : dayOff,
            ),
        });
    }

    return (
        <div className="space-y-6">
            <fieldset className="min-w-0">
                <legend className="text-sm font-medium text-slate-700">Office hours</legend>
                <p className="mt-1 text-xs text-slate-500">
                    In {timezone}, where it is now {formatInTimezone(new Date().toISOString(), timezone)}. To stay open
                    until midnight, close at 00:00 (12:00 AM). To stay open past midnight, add the rest to the next day.
                </p>
                <div className="mt-3 divide-y divide-slate-100">
                    {weekdays.map((name, day) => (
                        <div key={name} className="py-2.5">
                            <div className="flex flex-wrap items-start gap-x-4">
                                <span className="flex-1 py-2 text-sm lg:w-24 lg:flex-none">{name}</span>
                                <div className="order-last w-full min-w-0 space-y-2 lg:order-none lg:w-auto lg:flex-1">
                                    {value.days[day].length === 0 && (
                                        <p className="py-2 text-sm text-slate-500">Closed</p>
                                    )}
                                    {value.days[day].map((hours, index) => (
                                        <Range
                                            key={index}
                                            label={value.days[day].length > 1 ? `${name}, part ${index + 1}` : name}
                                            hours={hours}
                                            onChange={(changed) =>
                                                setDay(
                                                    day,
                                                    value.days[day].map((current, position) =>
                                                        position === index ? changed : current,
                                                    ),
                                                )
                                            }
                                            onRemove={() =>
                                                setDay(
                                                    day,
                                                    value.days[day].filter((_, position) => position !== index),
                                                )
                                            }
                                        />
                                    ))}
                                </div>
                                {value.days[day].length < 6 && (
                                    <button
                                        type="button"
                                        aria-label={`Add hours on ${name}`}
                                        onClick={() => setDay(day, [...value.days[day], nextHours(value.days[day])])}
                                        className="py-2 text-sm font-medium text-emerald-700 hover:underline"
                                    >
                                        Add hours
                                    </button>
                                )}
                            </div>
                            <ErrorText text={errorUnder(`office_hours.days.${day}`)} />
                        </div>
                    ))}
                </div>
                <ErrorText text={errors.office_hours ?? errors['office_hours.days']} />
            </fieldset>

            <fieldset className="min-w-0 space-y-2">
                <legend className="text-sm font-medium text-slate-700">Days off</legend>
                <p className="text-xs text-slate-500">Closed all day, such as on public holidays.</p>
                {value.days_off.map((dayOff, index) => (
                    <div key={index}>
                        <div className="flex gap-2">
                            <Input
                                type="date"
                                aria-label={`Day off ${index + 1}`}
                                required
                                className="max-w-44"
                                value={dayOff.date}
                                onChange={(event) => setDayOff(index, { date: event.target.value })}
                            />
                            <Input
                                aria-label={`Name of day off ${index + 1}`}
                                placeholder="Name (optional)"
                                maxLength={100}
                                value={dayOff.name ?? ''}
                                onChange={(event) => setDayOff(index, { name: event.target.value })}
                            />
                            <Button
                                type="button"
                                variant="secondary"
                                aria-label={`Remove day off ${index + 1}`}
                                onClick={() =>
                                    onChange({
                                        ...value,
                                        days_off: value.days_off.filter((_, position) => position !== index),
                                    })
                                }
                            >
                                ×
                            </Button>
                        </div>
                        <ErrorText text={errorUnder(`office_hours.days_off.${index}`)} />
                    </div>
                ))}
                <ErrorText text={errors['office_hours.days_off']} />
                {value.days_off.length < 100 && (
                    <Button
                        type="button"
                        variant="secondary"
                        onClick={() => onChange({ ...value, days_off: [...value.days_off, { date: '', name: null }] })}
                    >
                        Add day off
                    </Button>
                )}
            </fieldset>
        </div>
    );
}

/** Phones are too narrow for AM and PM next to the browser's clock icon. */
const timeInput = 'min-w-0 max-sm:[&::-webkit-calendar-picker-indicator]:hidden';

function Range({
    label,
    hours,
    onChange,
    onRemove,
}: {
    label: string;
    hours: OpenHours;
    onChange: (hours: OpenHours) => void;
    onRemove: () => void;
}) {
    return (
        <div className="flex items-center gap-2">
            <Input
                type="time"
                className={timeInput}
                aria-label={`${label}: opens`}
                required
                value={clock(hours.opens_at)}
                onChange={(event) => onChange({ ...hours, opens_at: event.target.value })}
            />
            <span className="text-sm text-slate-500">to</span>
            <Input
                type="time"
                className={timeInput}
                aria-label={`${label}: closes`}
                required
                value={clock(hours.closes_at)}
                onChange={(event) => onChange({ ...hours, closes_at: event.target.value })}
            />
            <Button type="button" variant="secondary" aria-label={`Remove ${label} hours`} onClick={onRemove}>
                ×
            </Button>
        </div>
    );
}

/** An empty day starts with ordinary hours, and a second part is for the manager to fill in. */
function nextHours(hours: OpenHours[]): OpenHours {
    return hours.length === 0 ? { opens_at: '09:00', closes_at: '18:00' } : { opens_at: '', closes_at: '' };
}

function ErrorText({ text }: { text?: string }) {
    return text ? <p className="mt-1 text-xs text-rose-600">{text}</p> : null;
}

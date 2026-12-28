import { useForm } from '@inertiajs/react';
import type { FormEvent, ReactNode } from 'react';

import { PeoplePicker } from '@/components/people';
import { Button, Card, Field, Select } from '@/components/ui';
import { useCompany } from '@/hooks/useCompany';
import AppLayout from '@/layouts/AppLayout';
import type { Team, User } from '@/types';

type AutoAssign = 'off' | 'everyone' | 'agents' | 'people' | 'team';

interface Props {
    settings: {
        auto_assign: AutoAssign;
        auto_assign_team_id: number | null;
        sends_read_receipts: boolean;
        saves_new_contacts: boolean;
    };
    user_ids: number[];
    teams: Team[];
    users: User[];
}

const choices: { value: AutoAssign; label: string }[] = [
    { value: 'off', label: 'Nobody. We assign chats ourselves' },
    { value: 'everyone', label: 'Everyone, in turn' },
    { value: 'agents', label: 'Agents only, in turn' },
    { value: 'people', label: 'The people I choose, in turn' },
    { value: 'team', label: 'A team, in turn' },
];

export default function Edit({ settings, user_ids, teams, users }: Props) {
    const { path } = useCompany();
    const { data, setData, put, processing, errors } = useForm({
        auto_assign: settings.auto_assign,
        auto_assign_team_id: settings.auto_assign_team_id,
        user_ids,
        sends_read_receipts: settings.sends_read_receipts,
        saves_new_contacts: settings.saves_new_contacts,
    });
    const team = teams.find((item) => item.id === data.auto_assign_team_id);

    function submit(event: FormEvent) {
        event.preventDefault();
        put(path('/inbox-settings'), { preserveScroll: true });
    }

    return (
        <AppLayout title="Inbox settings">
            <form onSubmit={submit} className="max-w-xl space-y-6">
                <Card title="New chats">
                    <div className="space-y-5">
                        <Field
                            label="Who gets new and reopened chats"
                            error={errors.auto_assign}
                            hint="Each chat goes to the next person. If nobody can take it, it waits under Unassigned in the inbox."
                        >
                            <Select
                                value={data.auto_assign}
                                onChange={(event) => setData('auto_assign', event.target.value as AutoAssign)}
                            >
                                {choices.map((choice) => (
                                    <option key={choice.value} value={choice.value}>
                                        {choice.label}
                                    </option>
                                ))}
                            </Select>
                        </Field>
                        {data.auto_assign === 'team' && (
                            <Field
                                label="Team"
                                error={errors.auto_assign_team_id}
                                hint={
                                    team?.users_count === 0
                                        ? 'Nobody is in this team yet, so its chats would stay unassigned.'
                                        : undefined
                                }
                            >
                                <Select
                                    value={data.auto_assign_team_id ?? ''}
                                    onChange={(event) =>
                                        setData('auto_assign_team_id', Number(event.target.value) || null)
                                    }
                                >
                                    <option value="">Choose a team</option>
                                    {teams.map((item) => (
                                        <option key={item.id} value={item.id}>
                                            {item.name}
                                        </option>
                                    ))}
                                </Select>
                            </Field>
                        )}
                        {data.auto_assign === 'people' && (
                            <PeoplePicker
                                label="People"
                                users={users}
                                chosen={data.user_ids}
                                error={errors.user_ids}
                                onChange={(ids) => setData('user_ids', ids)}
                            />
                        )}
                        <Checkbox
                            checked={data.saves_new_contacts}
                            onChange={(checked) => setData('saves_new_contacts', checked)}
                            label="Save new people as contacts"
                        >
                            Anyone who writes for the first time joins your saved contacts, in the default list.
                        </Checkbox>
                    </div>
                </Card>

                <Card title="Blue ticks">
                    <Checkbox
                        checked={data.sends_read_receipts}
                        onChange={(checked) => setData('sends_read_receipts', checked)}
                        label="Show contacts that we read their messages"
                    >
                        WhatsApp turns their ticks blue once someone here opens the chat.
                    </Checkbox>
                </Card>

                <Button type="submit" disabled={processing}>
                    Save
                </Button>
            </form>
        </AppLayout>
    );
}

function Checkbox({
    checked,
    onChange,
    label,
    children,
}: {
    checked: boolean;
    onChange: (checked: boolean) => void;
    label: string;
    children: ReactNode;
}) {
    return (
        <label className="flex items-start gap-3 text-sm">
            <input
                type="checkbox"
                className="mt-0.5 accent-emerald-600"
                checked={checked}
                onChange={(event) => onChange(event.target.checked)}
            />
            <span>
                <span className="font-medium text-slate-700">{label}</span>
                <span className="block text-slate-500">{children}</span>
            </span>
        </label>
    );
}

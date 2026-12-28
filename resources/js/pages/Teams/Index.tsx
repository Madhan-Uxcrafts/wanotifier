import { Link, router, useForm } from '@inertiajs/react';
import { type FormEvent, useState } from 'react';

import { LocalTable } from '@/components/LocalTable';
import { PeoplePicker } from '@/components/people';
import { Button, Dialog, EmptyState, Field, Input } from '@/components/ui';
import { useCompany } from '@/hooks/useCompany';
import AppLayout from '@/layouts/AppLayout';
import type { Team, User } from '@/types';

export default function Index({ teams, users }: { teams: Team[]; users: User[] }) {
    const { path } = useCompany();
    const [editing, setEditing] = useState<Team | 'new' | null>(null);

    function destroy(team: Team) {
        if (confirm(`Delete the team "${team.name}"? Its people and chats stay.`)) {
            router.delete(path(`/teams/${team.id}`), { preserveScroll: true });
        }
    }

    return (
        <AppLayout title="Teams" actions={<Button onClick={() => setEditing('new')}>New team</Button>}>
            <LocalTable
                rows={teams}
                searchBy={(team) => `${team.name} ${team.users?.map((user) => user.name).join(' ')}`}
                empty={
                    <EmptyState title="No teams yet">
                        Group people who answer the same kind of chats, such as Sales or Support, and give chats to the
                        whole group.
                    </EmptyState>
                }
                columns={[
                    {
                        label: 'Team',
                        sortBy: (team) => team.name,
                        render: (team) => (
                            <Link
                                href={path(`/conversations?team=${team.id}`)}
                                className="font-medium text-slate-900 hover:underline"
                            >
                                {team.name}
                            </Link>
                        ),
                    },
                    {
                        label: 'People',
                        sortBy: (team) => team.users?.length ?? 0,
                        render: (team) =>
                            team.users?.length ? (
                                team.users.map((user) => user.name).join(', ')
                            ) : (
                                <span className="text-slate-500">Nobody yet</span>
                            ),
                    },
                ]}
                actions={(team) => (
                    <span className="space-x-4">
                        <button onClick={() => setEditing(team)} className="text-emerald-700 hover:underline">
                            Edit
                        </button>
                        <button onClick={() => destroy(team)} className="text-rose-600 hover:underline">
                            Delete
                        </button>
                    </span>
                )}
            />
            {editing && (
                <TeamDialog team={editing === 'new' ? null : editing} users={users} onClose={() => setEditing(null)} />
            )}
        </AppLayout>
    );
}

function TeamDialog({ team, users, onClose }: { team: Team | null; users: User[]; onClose: () => void }) {
    const { path } = useCompany();
    const { data, setData, post, put, processing, errors } = useForm({
        name: team?.name ?? '',
        user_ids: team?.users?.map((user) => user.id) ?? [],
    });

    function submit(event: FormEvent) {
        event.preventDefault();
        const options = { preserveScroll: true, onSuccess: onClose };

        if (team) {
            put(path(`/teams/${team.id}`), options);
        } else {
            post(path('/teams'), options);
        }
    }

    return (
        <Dialog title={team ? 'Edit team' : 'New team'} onClose={onClose}>
            <form onSubmit={submit} className="space-y-5">
                <Field label="Name" error={errors.name}>
                    <Input value={data.name} onChange={(event) => setData('name', event.target.value)} />
                </Field>
                <PeoplePicker
                    label="People"
                    users={users}
                    chosen={data.user_ids}
                    error={errors.user_ids}
                    onChange={(ids) => setData('user_ids', ids)}
                />
                <div className="flex justify-end gap-2">
                    <Button type="button" variant="secondary" onClick={onClose}>
                        Close
                    </Button>
                    <Button type="submit" disabled={processing}>
                        Save team
                    </Button>
                </div>
            </form>
        </Dialog>
    );
}

import { router, useForm, usePage } from '@inertiajs/react';
import { type FormEvent, useState } from 'react';

import { LocalTable } from '@/components/LocalTable';
import { Button, Card, Dialog, EmptyState, Field, Input, Select } from '@/components/ui';
import { useCompany } from '@/hooks/useCompany';
import AppLayout from '@/layouts/AppLayout';
import type { Role, SharedProps, User } from '@/types';

interface Member extends User {
    role: Role;
}

interface Invitation {
    id: number;
    email: string;
    role: Role;
    expires_at: string;
}

const roleHints: Record<Role, string> = {
    owner: 'Everything, including the WhatsApp connection and other owners.',
    admin: 'Manages contacts, templates, broadcasts and the team, except owners.',
    agent: 'Answers chats and works with contacts.',
};

export default function Index({ members, invitations }: { members: Member[]; invitations: Invitation[] }) {
    const { company, path } = useCompany();
    const { auth } = usePage<SharedProps>().props;
    const [inviting, setInviting] = useState(false);
    const roles: Role[] = company.is_owner ? ['owner', 'admin', 'agent'] : ['admin', 'agent'];

    function changeRole(member: Member, role: string) {
        router.put(path(`/members/${member.id}`), { role }, { preserveScroll: true });
    }

    function remove(member: Member) {
        if (confirm(`Remove ${member.name} from ${company.name}? They lose access right away.`)) {
            router.delete(path(`/members/${member.id}`), { preserveScroll: true });
        }
    }

    function cancel(invitation: Invitation) {
        if (confirm(`Cancel the invitation for ${invitation.email}?`)) {
            router.delete(path(`/invitations/${invitation.id}`), { preserveScroll: true });
        }
    }

    return (
        <AppLayout title="Team" actions={<Button onClick={() => setInviting(true)}>Invite someone</Button>}>
            <LocalTable
                rows={members}
                searchBy={(member) => `${member.name} ${member.email}`}
                empty={<EmptyState title="No one here yet" />}
                columns={[
                    { label: 'Name', sortBy: (member) => member.name, render: (member) => member.name },
                    { label: 'Email', sortBy: (member) => member.email, render: (member) => member.email },
                    {
                        label: 'Role',
                        sortBy: (member) => member.role,
                        render: (member) =>
                            member.id !== auth.user?.id && roles.includes(member.role) ? (
                                <Select
                                    aria-label={`Role of ${member.name}`}
                                    value={member.role}
                                    onChange={(event) => changeRole(member, event.target.value)}
                                    className="w-32 capitalize"
                                >
                                    {roles.map((role) => (
                                        <option key={role} value={role}>
                                            {role}
                                        </option>
                                    ))}
                                </Select>
                            ) : (
                                <span className="capitalize">{member.role}</span>
                            ),
                    },
                ]}
                actions={(member) =>
                    member.id === auth.user?.id ? (
                        <span className="text-slate-400">You</span>
                    ) : (
                        roles.includes(member.role) && (
                            <button onClick={() => remove(member)} className="text-rose-600 hover:underline">
                                Remove
                            </button>
                        )
                    )
                }
            />

            {invitations.length > 0 && (
                <Card title="Waiting to join">
                    <ul className="divide-y divide-slate-100 text-sm">
                        {invitations.map((invitation) => (
                            <li key={invitation.id} className="flex items-center justify-between gap-4 py-2.5">
                                <span className="min-w-0 truncate">
                                    {invitation.email}{' '}
                                    <span className="text-slate-500">
                                        as {invitation.role},{' '}
                                        {new Date(invitation.expires_at) > new Date()
                                            ? `link expires ${new Date(invitation.expires_at).toLocaleDateString()}`
                                            : 'link expired; invite them again'}
                                    </span>
                                </span>
                                {roles.includes(invitation.role) && (
                                    <button
                                        onClick={() => cancel(invitation)}
                                        className="text-rose-600 hover:underline"
                                    >
                                        Cancel
                                    </button>
                                )}
                            </li>
                        ))}
                    </ul>
                </Card>
            )}

            {inviting && <InviteDialog roles={roles} onClose={() => setInviting(false)} />}
        </AppLayout>
    );
}

function InviteDialog({ roles, onClose }: { roles: Role[]; onClose: () => void }) {
    const { path } = useCompany();
    const { data, setData, post, processing, errors } = useForm({ email: '', role: 'agent' as Role });

    function submit(event: FormEvent) {
        event.preventDefault();
        post(path('/invitations'), { preserveScroll: true, onSuccess: onClose });
    }

    return (
        <Dialog title="Invite someone" onClose={onClose}>
            <form onSubmit={submit} className="space-y-5">
                <Field label="Email" error={errors.email}>
                    <Input
                        type="email"
                        autoFocus
                        value={data.email}
                        onChange={(event) => setData('email', event.target.value)}
                    />
                </Field>
                <Field label="Role" error={errors.role} hint={roleHints[data.role]}>
                    <Select
                        value={data.role}
                        onChange={(event) => setData('role', event.target.value as Role)}
                        className="capitalize"
                    >
                        {roles.map((role) => (
                            <option key={role} value={role}>
                                {role}
                            </option>
                        ))}
                    </Select>
                </Field>
                <div className="flex justify-end gap-2">
                    <Button type="button" variant="secondary" onClick={onClose}>
                        Close
                    </Button>
                    <Button type="submit" disabled={processing}>
                        Send invitation
                    </Button>
                </div>
            </form>
        </Dialog>
    );
}

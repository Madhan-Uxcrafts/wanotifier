import { Field, Input } from '@/components/ui';

interface Passwords {
    password: string;
    password_confirmation: string;
}

export function NewPasswordFields({
    data,
    error,
    onChange,
}: {
    data: Passwords;
    error?: string;
    onChange: (field: keyof Passwords, value: string) => void;
}) {
    return (
        <>
            <Field label="Password" error={error} hint="At least 8 characters.">
                <Input
                    type="password"
                    autoComplete="new-password"
                    value={data.password}
                    onChange={(event) => onChange('password', event.target.value)}
                />
            </Field>
            <Field label="Confirm password">
                <Input
                    type="password"
                    autoComplete="new-password"
                    value={data.password_confirmation}
                    onChange={(event) => onChange('password_confirmation', event.target.value)}
                />
            </Field>
        </>
    );
}

import { expect, it } from 'vite-plus/test';

import { placeholder } from './VariableInput';

it('writes the syntax the server reads', () => {
    expect(placeholder('first_name', '')).toBe('{first_name}');
    expect(placeholder('city', ' your city ')).toBe('{city|your city}');
    expect(placeholder('city', 'a {b}')).toBe('{city|a b}');
});

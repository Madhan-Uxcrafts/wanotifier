export interface RequestField {
    path: string;
    example: string;
}

const MAX_FIELDS = 200;

export function parseRequest(text: string): Record<string, unknown> | null {
    try {
        const value: unknown = JSON.parse(text);

        return value !== null && typeof value === 'object' && !Array.isArray(value)
            ? (value as Record<string, unknown>)
            : null;
    } catch {
        return null;
    }
}

/** A text, number or yes/no value as a message shows it, and nothing for anything else. */
export function asText(value: unknown): string {
    return typeof value === 'string' || typeof value === 'number' || typeof value === 'boolean' ? String(value) : '';
}

/** Follows a path such as `customer.phone` or `items.0.name`, as the server does. */
export function valueAt(value: unknown, path: string): unknown {
    return path
        .split('.')
        .reduce<unknown>(
            (current, key) =>
                current !== null && typeof current === 'object' && Object.hasOwn(current, key)
                    ? (current as Record<string, unknown>)[key]
                    : undefined,
            value,
        );
}

/** Every text, number and yes/no value in a request, with the path that leads to it. */
export function valueFields(value: unknown, prefix = ''): RequestField[] {
    if (value === null || value === undefined) {
        return [];
    }
    if (typeof value !== 'object') {
        return prefix ? [{ path: prefix, example: asText(value) }] : [];
    }

    return Object.entries(value)
        .flatMap(([key, child]) => valueFields(child, prefix ? `${prefix}.${key}` : key))
        .slice(0, MAX_FIELDS);
}

/** The paths of the lists of objects in a request, any of which could be its recipients. */
export function listFields(value: unknown, prefix = ''): string[] {
    if (value === null || typeof value !== 'object') {
        return [];
    }
    if (Array.isArray(value)) {
        return prefix && value.some((item) => item !== null && typeof item === 'object') ? [prefix] : [];
    }

    return Object.entries(value).flatMap(([key, child]) => listFields(child, prefix ? `${prefix}.${key}` : key));
}

/** One recipient of a sample request: the first in the list, or the request itself without a list. */
export function sampleRecipient(request: unknown, recipients: string | null): unknown {
    if (!recipients) {
        return request;
    }
    const found = valueAt(request, recipients);

    return Array.isArray(found) ? found[0] : found;
}

export type Answer<T> = { status: number; body: T | null };

/** Sends JSON exactly as it is, unlike a form, and answers with whatever the server says. `status` is 0 when it can't
 *  be reached. `keepalive` lets the request finish after the page is left. */
export async function sendJson<T>(
    method: 'POST' | 'PUT',
    url: string,
    data: unknown,
    keepalive = false,
): Promise<Answer<T>> {
    const token = /(?:^|; )XSRF-TOKEN=([^;]*)/.exec(document.cookie)?.[1] ?? '';

    try {
        const response = await fetch(url, {
            method,
            keepalive,
            credentials: 'same-origin',
            headers: {
                accept: 'application/json',
                'content-type': 'application/json',
                'x-requested-with': 'XMLHttpRequest',
                'x-xsrf-token': decodeURIComponent(token),
            },
            body: JSON.stringify(data),
        });

        return { status: response.status, body: (await response.json().catch(() => null)) as T | null };
    } catch {
        return { status: 0, body: null };
    }
}

import { usePage } from '@inertiajs/react';

import type { CurrentCompany, SharedProps } from '@/types';

/** The company named in the URL, and `path` to build links inside it. */
export function useCompany(): { company: CurrentCompany; path: (uri: string) => string } {
    const { company } = usePage<SharedProps>().props;

    if (!company) {
        throw new Error('This page needs a company in its URL.');
    }

    return { company, path: (uri) => `/${company.slug}${uri}` };
}

/**
 * Checks a view's input before anything is drawn. A view with issues shows them instead of a picture, because a
 * diagram drawn from a broken input still looks like a claim.
 *
 * Each issue has a code to match on, the path at fault, and a sentence saying what to fix.
 */

import type { Motion } from './motion';

export interface Issue {
    code: string;
    path: string;
    message: string;
}

export function duplicateIds(items: { id: string }[], path: string): Issue[] {
    const seen = new Set<string>();
    const issues: Issue[] = [];

    items.forEach((item, index) => {
        if (seen.has(item.id)) issues.push({ code: 'VIZ_ID_DUPLICATE', path: `${path}[${index}].id`, message: `Two marks are called ${item.id}. Give each its own id.` });
        seen.add(item.id);
    });

    return issues;
}

export function unknownEndpoints(known: ReadonlySet<string>, links: { from: string; to: string }[], path: string): Issue[] {
    const issues: Issue[] = [];

    links.forEach((link, index) => {
        for (const end of ['from', 'to'] as const) {
            if (!known.has(link[end])) issues.push({ code: 'VIZ_LINK_UNKNOWN_END', path: `${path}[${index}].${end}`, message: `Nothing is called ${link[end]}.` });
        }
    });

    return issues;
}

export function unknownTargets(known: ReadonlySet<string>, motion: Motion | null | undefined): Issue[] {
    if (!motion) return [];

    const issues: Issue[] = [];

    motion.cues.forEach((cue, index) => {
        if (!known.has(cue.target)) issues.push({ code: 'VIZ_CUE_UNKNOWN_TARGET', path: `motion.cues[${index}].target`, message: `A cue names ${cue.target}, which isn't drawn.` });
        if (cue.at < 0 || cue.duration < 0) issues.push({ code: 'VIZ_CUE_NEGATIVE_TIME', path: `motion.cues[${index}]`, message: 'A cue starts before the motion or lasts less than nothing.' });
    });

    return issues;
}

export function backwardsIntervals(intervals: { id: string; from: number; to: number | null }[], path: string): Issue[] {
    return intervals.flatMap((interval, index) =>
        interval.to !== null && interval.to < interval.from
            ? [{ code: 'VIZ_INTERVAL_BACKWARDS', path: `${path}[${index}]`, message: `${interval.id} ends before it starts.` }]
            : [],
    );
}

export function overLimit(count: number, limit: number, what: string, path: string): Issue[] {
    return count > limit
        ? [{ code: 'VIZ_OVER_LIMIT', path, message: `${count} ${what} is more than this view draws legibly (${limit}). Filter or group them first.` }]
        : [];
}

import type { Known } from '../../contracts/spinto';

export type KnownDescription =
    | { state: 'value'; label: null; reason: null }
    | { state: Exclude<Known<unknown>['state'], 'value'>; label: string; reason: string | null };

/**
 * What to say for a `Known` without a value. Each state keeps its own words, so "the run hasn't got
 * here yet", "the runtime never records this" and "the policy hides this" never read the same.
 */
export function describeKnown(known: Known<unknown>, labels: Partial<Record<Known<unknown>['state'], string>> = {}): KnownDescription {
    switch (known.state) {
        case 'value':
            return { state: 'value', label: null, reason: null };
        case 'none':
            return { state: 'none', label: labels.none ?? 'none', reason: null };
        case 'notYet':
            return { state: 'notYet', label: labels.notYet ?? 'not yet', reason: null };
        case 'unavailable':
            return { state: 'unavailable', label: labels.unavailable ?? 'no longer available', reason: known.reason };
        case 'redacted':
            return { state: 'redacted', label: labels.redacted ?? 'redacted', reason: known.reason };
        case 'unsupported':
            return { state: 'unsupported', label: labels.unsupported ?? 'not recorded by the runtime', reason: known.reason };
        case 'unknown':
            return { state: 'unknown', label: labels.unknown ?? 'unknown', reason: known.reason };
    }
}

export function valueOf<T>(known: Known<T>): T | undefined {
    return known.state === 'value' ? known.value : undefined;
}

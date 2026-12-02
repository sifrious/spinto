import type { Entry, Known, Source, WaitCondition, WaitState } from '../../../contracts/spinto';

/**
 * What the page knows about a wait or inbox entry. The store's `workflow_waits` row exists only
 * while the run owns the token, so after it ends the journal entry is all that is left.
 */
export interface ResolvedWait {
    token: string;
    state: WaitState;
    since: Known<string>;
    timeoutAt: Known<string>;
    resumedAt: Known<string>;
    /** `wait` when read from the store's waits table, `journal` when derived from the entry. */
    from: 'wait' | 'journal';
    source: Source;
    /** The store table the record came from, when the reader names one. */
    table: string | null;
}

export function waitFor(entry: Entry, waits: WaitCondition[]): ResolvedWait {
    const stored = waits.find(
        (wait) => (wait.entryId.state === 'value' && wait.entryId.value === entry.id) || wait.token === entry.name,
    );

    if (stored) {
        return {
            token: stored.token,
            state: stored.state,
            since: stored.since,
            timeoutAt: stored.timeoutAt,
            resumedAt: stored.resumedAt,
            from: 'wait',
            source: stored.provenance.source,
            table: stored.provenance.table,
        };
    }

    const ended = entry.status !== 'pending';
    const state: WaitState = !ended ? 'waiting' : entry.timedOut ? 'timedOut' : 'resumed';

    return {
        token: entry.name,
        state,
        since: { state: 'value', value: entry.startedAt },
        timeoutAt: entry.wakeAt,
        resumedAt:
            state === 'resumed'
                ? entry.finishedAt
                : state === 'waiting'
                  ? { state: 'notYet' }
                  : { state: 'none' },
        from: 'journal',
        source: entry.provenance.source,
        table: entry.provenance.table,
    };
}

/**
 * `unknown` is listed even where the contract doesn't have it yet: a purged run's wait has ended,
 * and the store no longer says whether a resume or its timeout ended it.
 */
export const waitStateWords: Record<WaitState | 'unknown', string> = {
    waiting: 'waiting',
    resumed: 'resumed',
    timedOut: 'timed out',
    claimed: 'claimed',
    unknown: 'ended, how is unknown',
};

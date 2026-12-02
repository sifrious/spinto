import type { ErrorRecord, Known } from '../../contracts/spinto';
import type { Span } from '../visualization/durationScale';
import type { AttemptTree, TraceLink } from './types';

/** One bar of the waterfall: a job attempt, an advance inside it, or a step try inside that. */
export interface WaterfallRow {
    key: string;
    depth: 0 | 1 | 2;
    kind: 'job' | 'advance' | 'try';
    title: string;
    /** What the row is, in words: `job attempt 2`, `advance`, `try 1`. */
    subtitle: string;
    /** A status word for `toneFor`. */
    status: string;
    from: string | null;
    to: string | null;
    /** Still going: the bar ends at the read time, not at a recorded end. */
    open: boolean;
    durationMs: number | null;
    error: ErrorRecord | null;
    /** Job attempts only. */
    trace: Known<TraceLink> | null;
    /** Job attempts only: `connection:job_id`, for the job's history. */
    job: string | null;
    /** Step tries only: the run's entry, for its inspector. */
    entryId: string | null;
    /** Why the row has no times, when it has none. */
    missing: string | null;
}

export interface Waterfall {
    /** From the earliest start to the latest end Spinto knows, or `null` when it knows no time at all. */
    span: Span | null;
    rows: WaterfallRow[];
}

const valueOf = <T>(known: Known<T>): T | null => (known.state === 'value' ? known.value : null);

const reasonOf = (known: Known<unknown>): string | null => ('reason' in known ? known.reason : known.state === 'notYet' ? 'Not finished yet.' : null);

const shift = (at: string, ms: number) => new Date(Date.parse(at) + ms).toISOString();

/** Times as the observer recorded them, or as long as it ran so far, or why there are none. */
function interval(startedAt: Known<string>, finishedAt: Known<string>, durationMs: Known<number>, readAt: string) {
    const from = valueOf(startedAt);
    const finished = valueOf(finishedAt);
    const open = from !== null && finished === null && finishedAt.state === 'notYet';
    const to = finished ?? (open ? readAt : null);
    const duration = valueOf(durationMs) ?? (from && to ? Date.parse(to) - Date.parse(from) : null);

    return { from, to, open, durationMs: duration, missing: from === null ? reasonOf(startedAt) : null };
}

/**
 * The attempt tree, flattened into the waterfall's rows in nesting order, on one time span: each job attempt, then the
 * advances it ran, then the step tries each advance ran (SPEC R32). A job attempt's start is its end minus its
 * duration, as the observer reports both. Nothing is guessed: a row without times draws no bar and says why.
 */
export function waterfall(tree: AttemptTree, readAt: string): Waterfall {
    const rows: WaterfallRow[] = [];

    tree.jobAttempts.forEach((job, jobIndex) => {
        const attempt = valueOf(job.attempt);

        if (attempt) {
            const to = valueOf(attempt.finishedAt);
            const duration = valueOf(attempt.durationMs);

            rows.push({
                key: `job:${attempt.job}:${attempt.attempt}`,
                depth: 0,
                kind: 'job',
                title: valueOf(attempt.name) ?? attempt.job,
                subtitle: `job attempt ${attempt.attempt}`,
                status: valueOf(attempt.outcome) ?? (attempt.finishedAt.state === 'notYet' ? 'running' : 'unknown'),
                from: to !== null && duration !== null ? shift(to, -duration) : null,
                to,
                open: false,
                durationMs: duration,
                error: valueOf(attempt.error),
                trace: attempt.trace,
                job: attempt.job,
                entryId: null,
                missing: to === null || duration === null ? (reasonOf(attempt.finishedAt) ?? reasonOf(attempt.durationMs)) : null,
            });
        } else {
            rows.push({
                key: `job:unobserved:${jobIndex}`,
                depth: 0,
                kind: 'job',
                title: 'Job attempt',
                subtitle: 'not observed',
                status: 'unknown',
                from: null,
                to: null,
                open: false,
                durationMs: null,
                error: null,
                trace: null,
                job: null,
                entryId: null,
                missing: reasonOf(job.attempt),
            });
        }

        job.advances.forEach((advance, advanceIndex) => {
            const times = interval(advance.startedAt, advance.finishedAt, advance.durationMs, readAt);

            rows.push({
                key: `${rows[rows.length - 1]!.key}:advance:${jobIndex}.${advanceIndex}`,
                depth: 1,
                kind: 'advance',
                title: advance.workflow,
                subtitle: 'advance',
                status: valueOf(advance.outcome) ?? (times.open ? 'running' : 'unknown'),
                ...times,
                error: null,
                trace: null,
                job: null,
                entryId: null,
            });

            advance.tries.forEach((attemptOfStep, tryIndex) => {
                const tryTimes = interval(attemptOfStep.startedAt, attemptOfStep.finishedAt, attemptOfStep.durationMs, readAt);

                rows.push({
                    key: `try:${jobIndex}.${advanceIndex}.${tryIndex}:${attemptOfStep.entryId}:${attemptOfStep.attempt}`,
                    depth: 2,
                    kind: 'try',
                    title: attemptOfStep.name,
                    subtitle: `try ${attemptOfStep.attempt}`,
                    status: valueOf(attemptOfStep.outcome) ?? (tryTimes.open ? 'running' : 'unknown'),
                    ...tryTimes,
                    error: valueOf(attemptOfStep.error),
                    trace: null,
                    job: null,
                    entryId: attemptOfStep.entryId,
                });
            });
        });
    });

    const starts = rows.flatMap((row) => (row.from ? [Date.parse(row.from)] : []));
    const ends = rows.flatMap((row) => (row.to ? [Date.parse(row.to)] : []));
    const span = starts.length > 0 && ends.length > 0 ? { start: new Date(Math.min(...starts)).toISOString(), end: new Date(Math.max(...ends)).toISOString() } : null;

    return { span, rows };
}

/** Whether any job attempt in the tree carries a trace identifier: without one, tracing isn't configured (SPEC R31). */
export function hasTraces(tree: AttemptTree): boolean {
    return tree.jobAttempts.some((job) => job.attempt.state === 'value' && job.attempt.value.trace.state === 'value');
}

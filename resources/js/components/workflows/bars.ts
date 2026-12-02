import type { BarSegment } from '../visualization/DurationBar';
import type { Entry } from '../../contracts/spinto';
import { between, formatDuration, isOverdue, scheduledPhrase as schedule, toneFor } from '../ui';
import { entryState } from './status';
import { entryEnd } from './timeline';

/**
 * What each entry's duration bar draws, and the sentence beside it. Every number comes from a
 * stored timestamp; scheduled times are drawn as scheduled and worded as "at" or "in", never as
 * having happened.
 */
export interface EntryBar {
    segments: BarSegment[];
    caption: string | null;
}

export function entryBar(entry: Entry, readAt: string, now: number): EntryBar {
    if (entry.status === 'abandoned') return abandonedBar(entry, readAt);

    const tone = toneFor(entryState(entry));
    const finished = entry.finishedAt.state === 'value' ? entry.finishedAt.value : null;
    const wake = entry.wakeAt.state === 'value' ? entry.wakeAt.value : null;
    const end = finished ?? readAt;
    const elapsed = formatDuration(between(entry.startedAt, end));
    const segments: BarSegment[] = [];

    if (entry.kind === 'step') {
        if (finished) {
            segments.push({ from: entry.startedAt, to: finished, variant: 'work', tone, label: elapsed });

            if (entry.tries > 1) {
                return { segments, caption: `${elapsed} across ${entry.tries} tries, including the backoff waits between them` };
            }

            return { segments, caption: entry.status === 'failed' ? `Failed after ${elapsed}` : null };
        }

        segments.push({ from: entry.startedAt, to: readAt, variant: 'waiting', tone, open: true, label: `${elapsed} so far` });

        if (wake && entry.error.state === 'value') {
            segments.push({ from: readAt, to: wake, variant: 'scheduled', tone, label: 'retry scheduled' });

            return { segments, caption: `Try ${entry.tries + 1} scheduled ${scheduledPhrase(wake, now)}` };
        }

        // Only a replay has this: a try had failed, and the next hadn't started at a time nobody recorded.
        if (entry.wakeAt.state === 'unknown') return { segments, caption: `Try ${entry.tries + 1} hasn’t started; when it’s due isn’t recorded` };

        return { segments, caption: `${elapsed} so far` };
    }

    if (entry.kind === 'sleep') {
        const planned = wake ? between(entry.startedAt, wake) : null;

        if (finished) {
            segments.push({ from: entry.startedAt, to: finished, variant: 'waiting', tone: 'info', label: elapsed });

            if (planned === null) return { segments, caption: `Slept ${elapsed}` };

            const late = between(wake!, finished);
            const lateness = late >= 1000 ? `, woke ${formatDuration(late)} after its scheduled time` : '';

            return { segments, caption: `Slept ${elapsed} of a scheduled ${formatDuration(planned)}${lateness}` };
        }

        segments.push({ from: entry.startedAt, to: readAt, variant: 'waiting', tone: 'info', open: true, label: `${elapsed} so far` });

        if (wake) {
            segments.push({ from: readAt, to: wake, variant: 'scheduled', tone: 'info', label: 'scheduled wake' });

            return { segments, caption: `Sleeping, ${elapsed} so far; wakes ${scheduledPhrase(wake, now)}` };
        }

        return { segments, caption: `Sleeping, ${elapsed} so far` };
    }

    // Waits and inbox reads: suspended until a resume arrives or the timeout passes.
    const timeout = wake ? formatDuration(between(entry.startedAt, wake)) : null;

    if (finished) {
        const ended = entry.endedBy.state === 'value' ? entry.endedBy.value : null;
        segments.push({ from: entry.startedAt, to: finished, variant: 'waiting', tone: ended === 'timedOut' ? 'warning' : 'info', label: elapsed });

        if (ended === null) return { segments, caption: `Ended after ${elapsed}; whether it was resumed or timed out isn’t known` };
        if (ended === 'timedOut') return { segments, caption: `Timed out after ${elapsed}` };

        return { segments, caption: timeout ? `Resumed after ${elapsed}, before its ${timeout} timeout` : `Resumed after ${elapsed}` };
    }

    segments.push({ from: entry.startedAt, to: readAt, variant: 'waiting', tone: 'info', open: true, label: `${elapsed} so far` });

    if (wake) {
        segments.push({ from: readAt, to: wake, variant: 'scheduled', tone: 'info', label: 'timeout' });

        return { segments, caption: `Waiting ${elapsed} so far; times out ${scheduledPhrase(wake, now)}` };
    }

    return { segments, caption: `Waiting ${elapsed} so far, with no timeout` };
}

/**
 * An entry the run left pending when it ended: drawn from when the run reached it to when the run ended, which its
 * duration measures, with nothing scheduled after.
 */
function abandonedBar(entry: Entry, readAt: string): EntryBar {
    const to = entryEnd(entry, readAt);

    if (to === null) return { segments: [], caption: 'Abandoned when the run ended' };

    const elapsed = formatDuration(between(entry.startedAt, to));

    return {
        segments: [{ from: entry.startedAt, to, variant: 'waiting', tone: toneFor('abandoned'), label: elapsed }],
        caption: `Abandoned: pending ${elapsed}, until the run ended`,
    };
}

/** `in 4 minutes`, or `(was due 2 minutes ago)` once the time has passed. */
function scheduledPhrase(at: string, now: number): string {
    return isOverdue(at, now) ? `(${schedule(at, now)})` : schedule(at, now);
}

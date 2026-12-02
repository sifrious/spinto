import type { RunDetail, Tone } from '../../../contracts/spinto';
import { evidenceOfSource } from '../core/evidence';
import type { TimelineInput, TimelineInterval, TimelineMarker } from '../fields/timelineLayout';

const toneOf: Record<string, Tone> = { completed: 'success', failed: 'danger', pending: 'info', unrecognized: 'neutral' };

/**
 * One lane per entry, in the order the run first reached them. A finished entry is drawn from its reach to its finish,
 * an unfinished one up to now and left open, and a sleep or wait that hasn't woken shows its scheduled time as a hollow,
 * dashed stretch. Retries are marked where the timeline recorded them.
 */
export function runTimeline(detail: RunDetail, now: number, width = 960): TimelineInput {
    const intervals: TimelineInterval[] = [];
    const markers: TimelineMarker[] = [];

    for (const entry of detail.entries) {
        const from = Date.parse(entry.startedAt);
        const finished = entry.finishedAt.state === 'value' ? Date.parse(entry.finishedAt.value) : null;

        intervals.push({
            id: entry.id,
            lane: entry.id,
            from,
            to: finished,
            label: entry.tries > 1 ? `${entry.tries} tries` : undefined,
            tone: toneOf[entry.status] ?? 'neutral',
            evidence: evidenceOfSource(entry.provenance.source),
        });

        if (finished === null && entry.wakeAt.state === 'value' && Date.parse(entry.wakeAt.value) > now) {
            intervals.push({ id: `${entry.id}:scheduled`, lane: entry.id, from: now, to: Date.parse(entry.wakeAt.value), label: 'scheduled', tone: 'info', evidence: 'scheduled' });
        }
    }

    for (const event of detail.timeline) {
        if (event.kind === 'retryScheduled' && event.entryId) {
            markers.push({ id: `retry:${event.seq}`, at: Date.parse(event.at), label: 'retry', lane: event.entryId, tone: 'warning', evidence: evidenceOfSource(event.source) });
        }

        if (event.kind === 'runCompleted' || event.kind === 'runFailed' || event.kind === 'runCancelled') {
            markers.push({ id: `run:${event.seq}`, at: Date.parse(event.at), label: event.label || event.kind.replace('run', 'run ').toLowerCase(), tone: event.kind === 'runFailed' ? 'danger' : undefined, evidence: evidenceOfSource(event.source) });
        }
    }

    return { lanes: detail.entries.map((entry) => ({ id: entry.id, label: entry.name })), intervals, markers, now, width };
}

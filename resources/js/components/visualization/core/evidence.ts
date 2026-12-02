import type { Known, Source } from '../../../contracts/spinto';

/**
 * How Spinto knows a thing it draws. Every mark in a visualization carries one, and each class has one look that means
 * the same in every view, so a dashed line never means "recorded" in one place and "scheduled" in another.
 *
 * - recorded: a row the runtime or a queue driver wrote, read as it is.
 * - observed: Spinto's own observation of a native signal, kept because the runtime overwrites it.
 * - derived: computed on read from recorded or observed rows, such as a count or a duration.
 * - scheduled: a future time the runtime has set, which hasn't happened yet.
 * - notRecorded: something that happened, but nobody kept a record of it.
 * - unknown: Spinto can't tell, and says why.
 * - conceptual: an illustration of how something works, drawn by hand, not read from any run.
 */
export type EvidenceClass = 'recorded' | 'observed' | 'derived' | 'scheduled' | 'notRecorded' | 'unknown' | 'conceptual';

export interface EvidenceEncoding {
    label: string;
    /** One sentence a legend or a screen reader can use. */
    meaning: string;
    /** SVG stroke-dasharray for lines and outlines of this class. `none` is solid. */
    dash: string;
    /** Whether shapes of this class are filled, hatched or left hollow. */
    fill: 'solid' | 'hatched' | 'hollow';
}

export const evidenceEncodings: Record<EvidenceClass, EvidenceEncoding> = {
    recorded: { label: 'Recorded', meaning: 'Read from a row the runtime wrote.', dash: 'none', fill: 'solid' },
    observed: { label: 'Observed', meaning: 'Spinto saw the native signal and kept it.', dash: 'none', fill: 'solid' },
    derived: { label: 'Derived', meaning: 'Computed from recorded rows when the page was read.', dash: 'none', fill: 'solid' },
    scheduled: { label: 'Scheduled', meaning: 'A time the runtime has set that hasn’t happened yet.', dash: '5 4', fill: 'hollow' },
    notRecorded: { label: 'Not recorded', meaning: 'It happened, but no record of it was kept.', dash: '2 3', fill: 'hatched' },
    unknown: { label: 'Unknown', meaning: 'Spinto can’t tell from what was recorded.', dash: '1 4', fill: 'hollow' },
    conceptual: { label: 'Illustration', meaning: 'Drawn to explain how it works, not read from a run.', dash: 'none', fill: 'solid' },
};

/** The class of a record, from the source its provenance names. */
export function evidenceOfSource(source: Source): EvidenceClass {
    switch (source) {
        case 'workflowStore':
        case 'runtimeApi':
        case 'queueStore':
            return 'recorded';
        case 'observation':
            return 'observed';
        case 'derived':
            return 'derived';
        case 'fixture':
            return 'conceptual';
    }
}

/**
 * The class of a value Spinto may or may not know. A value is as good as its source; `notYet` is scheduled only when
 * the caller says the runtime has set a time for it, because "hasn't happened" and "will happen at 12:00" differ.
 */
export function evidenceOfKnown<T>(known: Known<T>, source: Source, { scheduled = false } = {}): EvidenceClass {
    switch (known.state) {
        case 'value':
            return evidenceOfSource(source);
        case 'notYet':
            return scheduled ? 'scheduled' : 'unknown';
        case 'unavailable':
        case 'none':
            return 'notRecorded';
        case 'redacted':
        case 'unsupported':
        case 'unknown':
            return 'unknown';
    }
}

/** The classes a view actually uses, in legend order, so a legend lists only what's on screen. */
export function evidenceInUse(classes: Iterable<EvidenceClass>): EvidenceClass[] {
    const used = new Set(classes);

    return (Object.keys(evidenceEncodings) as EvidenceClass[]).filter((evidence) => used.has(evidence));
}

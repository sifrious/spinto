import type { CheckOutcome, Tone } from '../../../contracts/spinto';

/**
 * What a cell in a verification view can say. A check's four outcomes come from the evaluator; `notEvaluated` means
 * the run has no result for that behavior at all, and `unknown` means the result exists but can't be read. None of
 * them collapses into another, and only `pass` is ever drawn as a pass.
 */
export type CellOutcome = CheckOutcome | 'notEvaluated' | 'unknown';

export interface OutcomeEncoding {
    label: string;
    meaning: string;
    tone: Tone;
    /** A shape that tells the outcomes apart without colour. */
    glyph: 'check' | 'cross' | 'bar' | 'ring' | 'dot' | 'query';
}

export const outcomeEncodings: Record<CellOutcome, OutcomeEncoding> = {
    pass: { label: 'Pass', meaning: 'The run showed what the behavior expects.', tone: 'success', glyph: 'check' },
    fail: { label: 'Fail', meaning: 'The run showed something else.', tone: 'danger', glyph: 'cross' },
    blocked: { label: 'Blocked', meaning: 'The run doesn’t record what the check needs.', tone: 'warning', glyph: 'bar' },
    notRun: { label: 'Not run', meaning: 'The run hasn’t reached what the check reads.', tone: 'neutral', glyph: 'ring' },
    notEvaluated: { label: 'Not evaluated', meaning: 'There is no result for this run.', tone: 'neutral', glyph: 'dot' },
    unknown: { label: 'Unknown', meaning: 'A result exists but can’t be read.', tone: 'neutral', glyph: 'query' },
};

export const cellOutcomes = Object.keys(outcomeEncodings) as CellOutcome[];

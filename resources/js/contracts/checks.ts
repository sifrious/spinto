/*
 * The TypeScript mirror of src/contracts/checks.rs. Change both together.
 */

import type { EvidenceCheck, RunSummary } from './spinto';

/**
 * The ID prefix of an evidence check the host application declared, as in
 * `expectation:Welcome pack builds within 10 s`. Spinto's own checks never start with it. Such a
 * check's `detail` names the expected value, the observed value and the records it compared.
 */
export const EXPECTATION_PREFIX = 'expectation:';

/** One workflow's declared behaviors and their results on its latest finished runs, evaluated when read. */
export interface WorkflowBehaviors {
    workflow: string;
    /** The labels of the behaviors declared for the workflow, in the order they were declared. */
    behaviors: string[];
    /** Its newest finished runs first. */
    runs: BehaviorRun[];
}

/** A finished run and the result of each behavior declared for its workflow. */
export interface BehaviorRun {
    run: RunSummary;
    /** One check per behavior, in the order of `WorkflowBehaviors.behaviors`. */
    checks: EvidenceCheck[];
}

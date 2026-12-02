import { EXPECTATION_PREFIX, type CheckOutcome, type EvidenceCheck } from '../../contracts/spinto';

/** Whether a check is one the host application declared, rather than one of Spinto's own. */
export function isExpectation(check: EvidenceCheck): boolean {
    return check.id.startsWith(EXPECTATION_PREFIX);
}

/** A run's evidence, split into the host's expected behaviors and Spinto's own checks, each in its order. */
export function splitChecks(checks: EvidenceCheck[]): { behaviors: EvidenceCheck[]; own: EvidenceCheck[] } {
    return { behaviors: checks.filter(isExpectation), own: checks.filter((check) => !isExpectation(check)) };
}

// What needs attention first.
const order: CheckOutcome[] = ['fail', 'blocked', 'notRun', 'pass'];

const words: Record<CheckOutcome, string> = {
    fail: 'failed',
    blocked: 'blocked',
    notRun: 'not run',
    pass: 'passed',
};

/**
 * How a run's expected behaviors came out, worst first: `1 expected behavior failed`, `1 blocked`, or without the noun,
 * `1 failed`, `1 blocked`, where a label already names them. Outcomes no behavior had are left out.
 */
export function behaviorSummary(behaviors: EvidenceCheck[], { noun = true } = {}): Array<{ outcome: CheckOutcome; count: number; label: string }> {
    const counts = order.map((outcome) => ({ outcome, count: behaviors.filter((check) => check.outcome === outcome).length })).filter(({ count }) => count > 0);

    return counts.map(({ outcome, count }, index) => ({
        outcome,
        count,
        label: index === 0 && noun ? `${count} expected ${count === 1 ? 'behavior' : 'behaviors'} ${words[outcome]}` : `${count} ${words[outcome]}`,
    }));
}

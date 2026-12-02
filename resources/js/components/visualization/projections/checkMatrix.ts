import { EXPECTATION_PREFIX, type RunDetail } from '../../../contracts/spinto';
import type { MatrixInput } from '../fields/MatrixField';

/**
 * Runs against the behaviors the application declared for their workflow: one row per run, one column per behavior,
 * each cell the outcome the evaluator gave. A behavior a run has no result for is "not evaluated", never a pass.
 * Spinto's own checks (runtime agreement, store schema) stay on the run page and aren't columns here.
 */
export function checkMatrix(details: RunDetail[], href?: (runId: string) => string): MatrixInput {
    const columns = new Map<string, string>();

    for (const detail of details) {
        for (const check of detail.evidence) {
            if (check.id.startsWith(EXPECTATION_PREFIX) && !columns.has(check.id)) columns.set(check.id, check.label);
        }
    }

    return {
        rows: details.map((detail) => ({ id: detail.run.id, label: `${detail.run.id.slice(0, 8)} · ${detail.run.status}`, href: href?.(detail.run.id) })),
        columns: [...columns.entries()].map(([id, label]) => ({ id, label })),
        cells: Object.fromEntries(
            details.map((detail) => [
                detail.run.id,
                Object.fromEntries(detail.evidence.filter((check) => columns.has(check.id)).map((check) => [check.id, { outcome: check.outcome, detail: check.detail }])),
            ]),
        ),
    };
}

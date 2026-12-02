import recorded from '../../../../tests/fixtures/verification.json';
import type { WorkflowBehaviors } from '../../contracts/spinto';

/*
 * The verification page's records as the dashboard sent them for the demo data `scripts/demo/launch.sh` leaves: the
 * example's two behaviors on the newest finished runs of `customers.onboard`, one of them a run whose worker was killed
 * mid-step. tests/checks.rs reads the same file back through the Rust contract. Presentation only.
 */
export function results(): WorkflowBehaviors[] {
    return structuredClone(recorded) as WorkflowBehaviors[];
}

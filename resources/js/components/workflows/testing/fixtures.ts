import type { RunDetail } from '../../../contracts/spinto';
import completed from '../../../../../tests/fixtures/run-detail.completed.json';
import failed from '../../../../../tests/fixtures/run-detail.failed.json';
import retrying from '../../../../../tests/fixtures/run-detail.retrying.json';
import waiting from '../../../../../tests/fixtures/run-detail.waiting.json';
import checked from '../../../../../tests/fixtures/checks.completed.json';
import interrupted from '../../../../../tests/fixtures/checks.interrupted.json';

/**
 * The shared fixtures, typed as the contract: the reader's output for real runs of the onboarding
 * example. Each call returns a fresh copy, so a test may change it freely. Fixtures prove
 * presentation only, never runtime compatibility.
 */
const copy = (fixture: unknown) => structuredClone(fixture) as RunDetail;

export const completedRun = (): RunDetail => copy(completed);

export const waitingRun = (): RunDetail => copy(waiting);

/** The completed run, read earlier: its first provisioning try has failed and the next is scheduled. */
export const retryingRun = (): RunDetail => copy(retrying);

export const failedRun = (): RunDetail => copy(failed);

/** A real completed run with the onboarding example's expected behaviors: one fails, one is blocked. */
export const checkedRun = (): RunDetail => copy(checked);

/**
 * The same run, hand-edited so Spinto observed an interrupted try of `build welcome pack`. Its provenance says
 * `fixture`: it shows how the page draws an interrupted try, and proves nothing about the runtime.
 */
export const interruptedRun = (): RunDetail => copy(interrupted);

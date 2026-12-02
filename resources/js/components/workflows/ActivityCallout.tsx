import { Callout } from '@fluxui-dev/react';
import { ClockIcon, ExclamationTriangleIcon } from '@fluxui-dev/react/icons';
import type { RunSummary } from '../../contracts/spinto';
import { Command, KnownValue, Mono, Time } from '../ui';

/**
 * Why a run that should be moving isn't, for the three activities the clock and the waits table reveal: overdue,
 * resumed and waiting for a worker, and running on a lapsed lease. Each says what Spinto can and can't tell from the
 * workflow tables, and gives `workflow:recover`, which dispatches a wake-up job for every such run. Nothing for any
 * other activity.
 */
export function ActivityCallout({ run }: { run: Pick<RunSummary, 'activity' | 'wakeAt'> }) {
    const recover = (
        <div className="mt-2 max-w-md">
            <Command command="workflow:recover" label="Copy workflow:recover" />
        </div>
    );

    switch (run.activity) {
        case 'overdue':
            return (
                <Callout variant="warning" icon={ExclamationTriangleIcon} heading="Overdue: no worker has woken this run" data-activity="overdue">
                    <Callout.Text>
                        It was due to wake{' '}
                        <KnownValue value={run.wakeAt} labels={{ none: 'by now' }}>
                            {(at) => (
                                <>
                                    at <Time value={at} format="date" field="workflow_runs.wake_at" />
                                </>
                            )}
                        </KnownValue>
                        . Its wake-up job is late, or was lost; the workflow tables can’t tell which. Check that a queue worker is running.{' '}
                        <Mono>workflow:recover</Mono> dispatches the wake-up job again, for every overdue run.
                    </Callout.Text>
                    {recover}
                </Callout>
            );
        case 'awaitingWorker':
            return (
                <Callout variant="secondary" icon={ClockIcon} heading="Resumed, waiting for a worker" data-activity="awaitingWorker">
                    <Callout.Text>
                        A resume delivered the value this run waits for. It moves on when a queue worker takes its wake-up job; nobody needs to act on the run
                        itself. If no worker is running, start one. <Mono>workflow:recover</Mono> dispatches the wake-up job again if it was lost.
                    </Callout.Text>
                    {recover}
                </Callout>
            );
        case 'leaseLapsed':
            return (
                <Callout variant="warning" icon={ExclamationTriangleIcon} heading="Lease lapsed: the worker may have stopped" data-activity="leaseLapsed">
                    <Callout.Text>
                        A worker took this run and its lease ran out before it let go: the worker stopped, crashed or stalled in the middle of an advance. A
                        step it was running may have run without being recorded, and runs again on the next worker. <Mono>workflow:recover</Mono> dispatches
                        a wake-up job, so another worker takes the run over.
                    </Callout.Text>
                    {recover}
                </Callout>
            );
        default:
            return null;
    }
}

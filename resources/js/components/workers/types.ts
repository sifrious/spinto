/*
 * Queue worker processes, as Spinto's own check-ins see them (SPEC R26, STATE WorkerSighting), in the shape of the
 * observation contract. Until resources/js/contracts/ carries these records, they are written here; then this file
 * re-exports them from ../../contracts/spinto, and nothing that imports them changes.
 */
import type { Provenance, Source, Timestamp } from '../../contracts/spinto';

/** `notSeen` once a worker misses the check-ins Spinto expects from it. */
export type WorkerLiveness = 'seen' | 'notSeen';

export interface Worker {
    host: string;
    pid: number;
    startedAt: Timestamp;
    connection: string;
    /** The queues the process works, in the order it works them. */
    queues: string[];
    lastSeenAt: Timestamp;
    liveness: WorkerLiveness;
    /** When a worker that stopped checking in reads as not seen. */
    notSeenAfter: Timestamp;
    source: Source;
}

export interface Workers {
    /** How often each worker checks in. */
    checkInSeconds: number;
    workers: Worker[];
    provenance: Provenance;
}

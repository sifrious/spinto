/*
 * Where the application runs, and Laravel Cloud's own pages for what it manages (SPEC R26, R51). Until the
 * capabilities contract carries these records, they are written here in the contract's shape; then this file
 * re-exports them from ../../contracts/spinto, and nothing that imports them changes.
 */
import type { Known } from '../../contracts/spinto';

/**
 * Where Laravel Cloud shows something it manages. Cloud gives an application no organization or environment ID, so
 * the URL is the environment's dashboard when the operator configured one, and Cloud's front page otherwise.
 */
export interface CloudLink {
    url: string;
    /** Whether the operator configured the URL. */
    configured: boolean;
    /** What to open there, such as `Queues, then Failed jobs`. */
    label: string;
}

export type PlatformKind = 'laravelCloud' | 'selfHosted';

/** Where the application runs, from the signals the platform sets. */
export interface Platform {
    kind: PlatformKind;
    /** The signals found, such as `LARAVEL_CLOUD=1`. */
    signals: string[];
    cloud: Known<CloudLink>;
}

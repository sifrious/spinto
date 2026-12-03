import type { Capabilities, CheckOutcome, Known, QueueCapabilities, SizeSupport, TableSource } from '../../contracts/spinto';

/**
 * Whether this deployment lets Spinto read something: `supported`, `limited` (it reads part of it), `unsupported`
 * (with the reason), `unknown`, `unavailable` or `notAsked` for a queue driver that isn't answering or hasn't been
 * asked, or, for a check Spinto ran, the check's outcome.
 */
export type CapabilityStatus = 'supported' | 'limited' | 'unsupported' | 'unknown' | 'unavailable' | 'notAsked' | CheckOutcome;

/** One thing this deployment can or can't report, in words a developer can act on. */
export interface CapabilityRow {
    key: string;
    label: string;
    status: CapabilityStatus;
    /** What it means for this deployment, in a sentence. */
    detail: string;
    /** Why it isn't supported, as the server said it, when it isn't. */
    reason: string | null;
    /** Names to list under the detail, monospaced, such as event or table names. */
    values: string[];
    /** What a failed check found missing. */
    missing: string[];
    /** Where Spinto learned it, such as `config.workflow`. */
    source: string;
}

/** Capabilities about one part of the deployment, such as the workflow store. */
export interface CapabilityGroup {
    key: string;
    title: string;
    description: string;
    rows: CapabilityRow[];
}

const row = (fields: Pick<CapabilityRow, 'key' | 'label' | 'status' | 'detail' | 'source'> & Partial<CapabilityRow>): CapabilityRow => ({
    reason: null,
    values: [],
    missing: [],
    ...fields,
});

/**
 * A yes-or-no capability as a row: supported when the server says `true`, and otherwise the absence and its reason, so
 * a missing capability always says why.
 */
export function flag(known: Known<boolean>, yes: string, no: string): Pick<CapabilityRow, 'status' | 'detail' | 'reason'> {
    switch (known.state) {
        case 'value':
            return known.value ? { status: 'supported', detail: yes, reason: null } : { status: 'unsupported', detail: no, reason: null };
        case 'unknown':
            return { status: 'unknown', detail: no, reason: known.reason };
        case 'unsupported':
        case 'unavailable':
        case 'redacted':
            return { status: 'unsupported', detail: no, reason: known.reason };
        default:
            return { status: 'unsupported', detail: no, reason: null };
    }
}

/**
 * Tables Spinto reads as a row: supported when every column it reads is there, the check's outcome when not, and
 * the absence's reason when the deployment keeps no such tables.
 */
export function tables(known: Known<TableSource>, yes: string, no: string): Pick<CapabilityRow, 'status' | 'detail' | 'reason' | 'values' | 'missing'> {
    if (known.state !== 'value') return { ...flag({ ...known } as Known<boolean>, yes, no), values: [], missing: [] };

    const { schema } = known.value;

    return {
        status: schema.outcome === 'pass' ? 'supported' : schema.outcome,
        detail: schema.outcome === 'pass' ? yes : schema.detail,
        reason: null,
        values: known.value.tables,
        missing: schema.missing,
    };
}

/** How one connection's driver reports its queue's size, and what came of asking it last. This page asks no driver. */
function sizes(size: SizeSupport): CapabilityRow {
    const driver = capitalize(`the \`${size.driver}\` driver`);
    const { accuracy, probe } = size;
    const fields = { key: `sizes:${size.connection}`, label: `Queue sizes on ${size.connection}`, source: `config.queue.connections.${size.connection}` };
    const counts =
        accuracy.state !== 'value'
            ? 'Spinto shows no counts for this connection, never zeros.'
            : accuracy.value === 'exact'
              ? `${driver} counts every pending, delayed and reserved job.`
              : `${driver} estimates its counts, so they are marked approximate.`;

    if (probe?.state === 'notAsked') {
        const asked = probe.askedAt ? 'Spinto is asking it, and has no answer yet.' : 'Spinto hasn’t asked it since the application started: opening Queues does.';

        return row({ ...fields, status: 'notAsked', detail: `${counts} ${asked}` });
    }
    if (probe?.reason && (probe.state === 'stale' || probe.state === 'unavailable')) {
        return row({ ...fields, status: 'unavailable', detail: probe.state === 'stale' ? `${counts} Spinto shows its last answer, marked stale.` : counts, reason: probe.detail });
    }
    if (accuracy.state === 'value') return row({ ...fields, status: accuracy.value === 'exact' ? 'supported' : 'limited', detail: counts });

    return row({ ...fields, status: accuracy.state === 'unknown' ? 'unknown' : 'unsupported', detail: counts, reason: 'reason' in accuracy ? accuracy.reason : null });
}

const capitalize = (text: string) => text.charAt(0).toUpperCase() + text.slice(1);

/** The queue, job and platform capabilities, as groups after the workflow store's. */
export function queueGroups(queues: QueueCapabilities): CapabilityGroup[] {
    const { platform } = queues;

    return [
        {
            key: 'queues',
            title: 'Queues and jobs',
            description: 'What the queue drivers and the queue’s tables let Spinto read.',
            rows: [
                ...queues.sizes.map(sizes),
                row({
                    key: 'failedJobs',
                    label: 'Failed jobs',
                    source: 'config.queue.failed',
                    ...tables(queues.failedJobs, 'Spinto lists jobs that failed for good, with their redacted payloads.', 'Spinto lists no failed jobs.'),
                }),
                row({
                    key: 'cloudFailedJobs',
                    label: 'Laravel Cloud’s failed jobs',
                    source: 'config.queue.connections',
                    ...flag(
                        queues.cloudFailedJobs.state === 'value' ? { state: 'value', value: true } : (queues.cloudFailedJobs as Known<boolean>),
                        'Laravel Cloud keeps the managed queues’ failed jobs; Spinto links to them.',
                        'No managed queue’s failed jobs to link to.',
                    ),
                }),
                row({
                    key: 'batches',
                    label: 'Batches',
                    source: 'config.queue.batches',
                    ...tables(queues.batches, 'Spinto lists batches with their counts and member jobs.', 'Spinto lists no batches.'),
                }),
                row({
                    key: 'jobHistory',
                    label: 'Job history and workers',
                    source: 'spinto_observations, spinto_worker_sightings',
                    ...tables(queues.jobHistory, 'Spinto records each job attempt after it was installed, with its outcome and duration.', 'Spinto shows no job attempts.'),
                }),
            ],
        },
        {
            key: 'tracing',
            title: 'Tracing',
            description: 'Whether the application exports traces Spinto can link to.',
            rows: [
                row({
                    key: 'tracing',
                    label: 'Traces',
                    source: 'OTEL_EXPORTER_OTLP_*',
                    ...(queues.tracing.state === 'value'
                        ? { status: 'supported' as const, detail: queues.tracing.value }
                        : flag(queues.tracing as Known<boolean>, '', 'Spinto shows no trace IDs or trace links.')),
                }),
            ],
        },
        {
            key: 'platform',
            title: 'Hosting platform',
            description: 'Where the application runs, and what the platform keeps instead of Spinto.',
            rows: [
                row({
                    key: 'platform',
                    label: 'Laravel Cloud',
                    source: 'LARAVEL_CLOUD',
                    ...(platform.kind === 'laravelCloud'
                        ? { status: 'supported' as const, detail: 'The application runs on Laravel Cloud. Spinto links to Cloud for what Cloud manages.', values: platform.signals }
                        : {
                              status: 'unsupported' as const,
                              detail: 'Self-hosted: Spinto shows what it reads itself, and links to no platform.',
                              reason: 'reason' in platform.cloud ? platform.cloud.reason : null,
                          }),
                }),
            ],
        },
    ];
}

const histories: Record<string, Pick<CapabilityRow, 'status' | 'detail'>> = {
    tryCountAndLastError: {
        status: 'limited',
        detail: "The runtime keeps each step's try count and the last failed try's error. Spinto's observer adds each earlier try's time and error, and a try a stopped worker cut short, for the tries it saw after it was installed.",
    },
};

const payloadPolicies: Record<string, Pick<CapabilityRow, 'status' | 'detail'>> = {
    redacted: {
        status: 'limited',
        detail: 'Inputs, outputs and errors are shown with credential-looking values replaced, each replacement marked. Hidden context is never shown or named.',
    },
    hidden: {
        status: 'unsupported',
        detail: 'Inputs, outputs and errors are never shown. Set SPINTO_PAYLOADS=redacted to show them with credentials replaced.',
    },
};

/**
 * What the environment page lists, from the `Capabilities` contract: one group per part of the deployment, one row
 * per capability. Pure, so a new capability in the contract becomes a new row here, and the page draws it unchanged.
 */
export function capabilityGroups(capabilities: Capabilities): CapabilityGroup[] {
    const { store, schema } = capabilities;
    const connection = store.connection ? `the \`${store.connection}\` connection` : 'the default connection';
    const history = histories[capabilities.attemptHistory] ?? { status: 'unknown' as const, detail: `The runtime reports its try history as “${capabilities.attemptHistory}”, which this version of Spinto doesn't know.` };
    const payloads = payloadPolicies[capabilities.payloads] ?? { status: 'unknown' as const, detail: `The payload policy is “${capabilities.payloads}”, which this version of Spinto doesn't know.` };

    return [
        {
            key: 'workflows',
            title: 'Workflows',
            description: `What the default workflow store, \`${store.name}\` (the ${store.driver} driver), lets Spinto read.`,
            rows: [
                row({
                    key: 'listing',
                    label: 'Listing runs',
                    source: 'config.workflow',
                    ...flag(
                        capabilities.listing,
                        `Spinto lists, counts, filters and searches runs in the store's tables on ${connection}.`,
                        "Spinto can open one run by its ID, but can't list, count or search runs.",
                    ),
                }),
                row({
                    key: 'stepOutputs',
                    label: 'Step outputs',
                    source: 'config.workflow',
                    ...flag(capabilities.stepOutputs, "Each step's stored output is shown in the run's inspector, after the payload policy.", 'Step outputs are never shown.'),
                }),
                row({ key: 'attemptHistory', label: 'Try history', source: 'workflow_steps, spinto_observations', ...history }),
                row({
                    key: 'runtimeEvents',
                    label: 'Runtime events',
                    source: 'laravel::workflow::events',
                    status: capabilities.runtimeEvents.length > 0 ? 'supported' : 'unsupported',
                    detail: capabilities.runtimeEvents.length > 0 ? 'The events the runtime fires when a run ends.' : "The runtime fires no events Spinto can listen for.",
                    values: capabilities.runtimeEvents,
                }),
            ],
        },
        {
            key: 'store',
            title: 'Workflow store',
            description: 'The tables Spinto reads, and whether they have every column it reads.',
            rows: [
                row({
                    key: 'schema',
                    label: 'Store tables',
                    source: store.connection ? `connection ${store.connection}` : 'default connection',
                    status: schema.outcome,
                    detail: schema.detail,
                    values: Object.values(store.tables),
                    missing: schema.missing,
                }),
            ],
        },
        ...queueGroups(capabilities.queues),
        {
            key: 'access',
            title: 'What pages show',
            description: 'How Spinto treats stored values, and what it never does.',
            rows: [
                row({ key: 'payloads', label: 'Payloads', source: 'SPINTO_PAYLOADS', ...payloads }),
                row({
                    key: 'readOnly',
                    label: 'Changing runs',
                    source: 'Spinto',
                    status: capabilities.readOnly ? 'unsupported' : 'supported',
                    detail: capabilities.readOnly
                        ? 'Spinto only reads. Each action shows the command that does it, such as workflow:retry, workflow:cancel or workflow:resume, for you to run.'
                        : 'Spinto can change runs.',
                }),
            ],
        },
    ];
}

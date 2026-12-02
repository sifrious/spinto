import type { Capabilities, CheckOutcome, Known } from '../../contracts/spinto';

/**
 * Whether this deployment lets Spinto read something: `supported`, `limited` (it reads part of it), `unsupported`
 * (with the reason), `unknown`, or, for a check Spinto ran, the check's outcome.
 */
export type CapabilityStatus = 'supported' | 'limited' | 'unsupported' | 'unknown' | CheckOutcome;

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

const histories: Record<string, Pick<CapabilityRow, 'status' | 'detail'>> = {
    tryCountAndLastError: {
        status: 'limited',
        detail: "The runtime keeps each step's try count and the last failed try's error. Earlier tries' errors, and a try a stopped worker cut short, aren't recorded.",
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
                row({ key: 'attemptHistory', label: 'Try history', source: 'workflow_steps', ...history }),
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

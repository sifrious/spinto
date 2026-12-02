import { Callout } from '@fluxui-dev/react';
import { ArrowTopRightOnSquareIcon, InformationCircleIcon } from '@fluxui-dev/react/icons';
import type { Known } from '../../contracts/spinto';
import { Identifier, KnownValue, Mono, externalHref } from '../ui';
import type { TraceLink } from './types';

/**
 * A record's trace: its trace ID, copyable, and a link to the configured trace viewer (SPEC R30). Without a trace ID
 * it says tracing isn't configured, and without a viewer it says so, instead of drawing an empty trace (SPEC R31).
 */
export function TraceLinkView({ trace }: { trace: Known<TraceLink> }) {
    if (trace.state !== 'value') return <KnownValue value={trace} labels={{ unsupported: 'tracing isn’t configured', none: 'no trace' }} />;

    const href = trace.value.url.state === 'value' ? externalHref(trace.value.url.value) : null;

    return (
        <span className="inline-flex flex-wrap items-center gap-x-3 gap-y-1" data-trace={trace.value.traceId}>
            <Identifier value={trace.value.traceId} label="trace ID" />
            {href ? (
                <a
                    href={href}
                    target="_blank"
                    rel="noopener noreferrer"
                    className="inline-flex items-center gap-1 text-sm font-medium text-(--color-accent-content) underline-offset-4 hover:underline"
                >
                    Open trace
                    <ArrowTopRightOnSquareIcon variant="micro" className="size-3.5" aria-hidden="true" />
                    <span className="sr-only"> (opens in a new tab)</span>
                </a>
            ) : trace.value.url.state === 'value' ? (
                <span className="text-sm text-zinc-500 dark:text-zinc-400">the trace viewer link isn’t a web address</span>
            ) : (
                <KnownValue value={trace.value.url} labels={{ unsupported: 'no trace viewer configured' }} />
            )}
        </span>
    );
}

/** What a run's attempt tree says when no job attempt carries a trace ID (SPEC R31). */
export function TracingNotConfigured() {
    return (
        <Callout variant="secondary" icon={InformationCircleIcon} heading="Tracing isn’t configured" data-tracing="off">
            <Callout.Text>
                Spinto still nests the job attempts, advances and step tries its own observer saw, with their timings. The spans inside them live in a trace
                backend: export traces with OpenTelemetry (<Mono>OTEL_EXPORTER_OTLP_TRACES_ENDPOINT</Mono>), and set <Mono>SPINTO_TRACE_URL</Mono> to your trace
                viewer’s page for one trace, with <Mono>{'{trace_id}'}</Mono> where the ID goes.
            </Callout.Text>
        </Callout>
    );
}

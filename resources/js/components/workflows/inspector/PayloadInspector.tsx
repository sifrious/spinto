import { Button, Callout, Tooltip } from '@fluxui-dev/react';
import { ChevronRightIcon, LockClosedIcon } from '@fluxui-dev/react/icons';
import { createContext, use, useMemo, useState } from 'react';
import type { Payload, RedactedJson } from '../../../contracts/spinto';
import { CopyButton, KnownValue, formatBytes, type KnownLabels } from '../../ui';
import { type JsonNode, buildTree, containerPointers, initiallyOpen, summary } from './jsonTree';
import { Section } from './Section';

/** Why a value in the tree reads "redacted". The policy runs on the server, before the page gets it. */
export const REDACTION_REASON = "Hidden by Spinto's payload policy before it left the server (SPINTO_PAYLOADS, SPINTO_REDACT_KEYS).";

const scalarStyles: Record<string, string> = {
    string: 'text-emerald-700 dark:text-emerald-400',
    number: 'text-sky-700 dark:text-sky-300',
    boolean: 'text-violet-700 dark:text-violet-300',
    null: 'text-violet-700 dark:text-violet-300',
};

/** Whether payloads start with every level open, as a report's do: paper has nothing to expand. */
export const PayloadsOpen = createContext(false);

/**
 * A stored JSON value after the payload policy: a collapsible, monospaced tree with redacted values
 * marked in place, the stored size, a truncation notice, and a copy button for exactly what is shown.
 */
export function PayloadInspector({ title, payload, labels }: { title: string; payload: Payload; labels?: KnownLabels }) {
    if (payload.state !== 'value') {
        return (
            <Section title={title}>
                <p className="text-sm" data-payload={payload.state}>
                    <KnownValue value={payload} labels={labels} reason="below">
                        {() => null}
                    </KnownValue>
                </p>
            </Section>
        );
    }

    return <PayloadTree title={title} value={payload.value} />;
}

function PayloadTree({ title, value }: { title: string; value: RedactedJson }) {
    const tree = useMemo(() => buildTree(value.json, value.redactedPaths), [value]);
    const all = useMemo(() => containerPointers(tree), [tree]);
    const everyLevel = use(PayloadsOpen);
    const [open, setOpen] = useState(() => (everyLevel ? new Set(all) : initiallyOpen(tree)));
    const shown = useMemo(() => JSON.stringify(value.json, null, 2), [value]);
    const redactions = value.redactedPaths.length;

    const toggle = (pointer: string) =>
        setOpen((current) => {
            const next = new Set(current);

            if (next.has(pointer)) next.delete(pointer);
            else next.add(pointer);

            return next;
        });

    return (
        <Section
            title={title}
            aside={
                <span className="flex items-center gap-1">
                    {all.length > 1 && (
                        <Button size="xs" variant="subtle" onClick={() => setOpen(open.size >= all.length ? new Set([tree.pointer]) : new Set(all))}>
                            {open.size >= all.length ? 'Collapse' : 'Expand all'}
                        </Button>
                    )}
                    <CopyButton value={shown} label={`Copy ${title.toLowerCase()} as JSON`} />
                </span>
            }
        >
            <p className="flex flex-wrap gap-x-3 text-xs text-zinc-500 dark:text-zinc-400">
                <span>{formatBytes(value.bytes)} stored</span>
                {redactions > 0 && (
                    <span className="text-amber-700 dark:text-amber-300">
                        {redactions === 1 ? '1 value redacted' : `${redactions} values redacted`}
                    </span>
                )}
            </p>
            {value.truncated && (
                <Callout variant="warning" icon={LockClosedIcon} heading="Cut to the payload limit">
                    <Callout.Text>
                        The stored value is {formatBytes(value.bytes)}. This shows the part within SPINTO_PAYLOAD_LIMIT.
                    </Callout.Text>
                </Callout>
            )}
            <div className="overflow-x-auto rounded-lg border border-zinc-200 bg-zinc-50 py-2 ps-6 pe-3 font-mono text-xs leading-5 dark:border-zinc-700 dark:bg-zinc-900/60" data-json-tree>
                {tree.type === 'object' || tree.type === 'array' ? (
                    <Node node={tree} open={open} toggle={toggle} />
                ) : (
                    <Scalar node={tree} />
                )}
            </div>
            {tree.type === 'null' && <p className="text-xs text-zinc-500 dark:text-zinc-400">The stored value is JSON null, which is a value: the entry returned nothing.</p>}
        </Section>
    );
}

function Scalar({ node }: { node: JsonNode }) {
    if (node.redacted) {
        return (
            <Tooltip content={REDACTION_REASON}>
                <span
                    tabIndex={0}
                    data-redacted={node.pointer}
                    className="inline-flex items-center gap-1 rounded bg-amber-100 px-1 font-sans text-[11px] font-medium text-amber-800 dark:bg-amber-400/15 dark:text-amber-300"
                >
                    <LockClosedIcon variant="micro" aria-hidden="true" className="size-3" />
                    redacted
                    <span className="sr-only">: {REDACTION_REASON}</span>
                </span>
            </Tooltip>
        );
    }

    return <span className={scalarStyles[node.type]}>{node.text}</span>;
}

function Key({ name }: { name: string | null }) {
    if (name === null) return null;

    return <span className="text-zinc-700 dark:text-zinc-300">{JSON.stringify(name)}: </span>;
}

function Node({ node, open, toggle, isIndex = false }: { node: JsonNode; open: Set<string>; toggle: (pointer: string) => void; isIndex?: boolean }) {
    const keyLabel = isIndex ? null : node.key;

    if (node.type !== 'object' && node.type !== 'array') {
        return (
            <div className="whitespace-nowrap">
                {isIndex ? <span className="text-zinc-500 dark:text-zinc-400">{node.key}: </span> : <Key name={keyLabel} />}
                <Scalar node={node} />
            </div>
        );
    }

    const expanded = open.has(node.pointer);
    const [first, last] = node.type === 'array' ? ['[', ']'] : ['{', '}'];

    if (node.children.length === 0) {
        return (
            <div className="whitespace-nowrap">
                {isIndex ? <span className="text-zinc-500 dark:text-zinc-400">{node.key}: </span> : <Key name={keyLabel} />}
                <span className="text-zinc-500 dark:text-zinc-400">{summary(node)}</span>
            </div>
        );
    }

    return (
        <div>
            <button
                type="button"
                aria-expanded={expanded}
                onClick={() => toggle(node.pointer)}
                className="-ms-4 inline-flex items-center gap-0.5 rounded whitespace-nowrap hover:bg-zinc-900/5 dark:hover:bg-white/5"
            >
                <ChevronRightIcon variant="micro" aria-hidden="true" className={`size-3.5 text-zinc-400 transition-transform motion-reduce:transition-none ${expanded ? 'rotate-90' : ''}`} />
                {isIndex ? <span className="text-zinc-500 dark:text-zinc-400">{node.key}: </span> : <Key name={keyLabel} />}
                <span className="text-zinc-500 dark:text-zinc-400">{expanded ? first : summary(node)}</span>
            </button>
            {expanded && (
                <>
                    <div className="ms-1 border-s border-zinc-200 ps-4 dark:border-zinc-700">
                        {node.children.map((child) => (
                            <Node key={child.pointer} node={child} open={open} toggle={toggle} isIndex={node.type === 'array'} />
                        ))}
                    </div>
                    <span className="text-zinc-500 dark:text-zinc-400">{last}</span>
                </>
            )}
        </div>
    );
}

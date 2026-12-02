import { Callout } from '@fluxui-dev/react';
import { ExclamationTriangleIcon } from '@fluxui-dev/react/icons';
import type { ErrorRecord, Known } from '../../../contracts/spinto';
import { CopyButton, KnownValue } from '../../ui';
import { Section } from './Section';

/**
 * An error as the store kept it: the first line large enough to read at a glance, the whole text
 * in a scrollable block. React escapes every character; nothing here is ever parsed as markup.
 */
export function ErrorInspector({ title = 'Error', error, note }: { title?: string; error: Known<ErrorRecord>; note?: string }) {
    if (error.state === 'none') return null;

    return (
        <Section title={title} aside={error.state === 'value' ? <CopyButton value={error.value.message} label="Copy the error" /> : undefined}>
            <KnownValue value={error} reason="below">
                {(record) => (
                    <div className="space-y-2" data-error>
                        <Callout variant="danger" icon={ExclamationTriangleIcon}>
                            <Callout.Heading className="break-words">{record.firstLine}</Callout.Heading>
                        </Callout>
                        {record.message.trim() !== record.firstLine.trim() && (
                            <pre
                                // Focusable, so a keyboard can scroll a long message.
                                tabIndex={0}
                                className="max-h-64 overflow-auto rounded-lg border border-zinc-200 bg-zinc-50 p-3 font-mono text-xs leading-5 whitespace-pre-wrap break-words text-zinc-800 outline-none focus-visible:ring-2 focus-visible:ring-sky-500 dark:border-zinc-700 dark:bg-zinc-900/60 dark:text-zinc-200"
                            >
                                {record.message}
                            </pre>
                        )}
                        {note && <p className="text-xs text-zinc-500 dark:text-zinc-400">{note}</p>}
                    </div>
                )}
            </KnownValue>
        </Section>
    );
}

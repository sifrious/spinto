import { Callout } from '@fluxui-dev/react';
import { ExclamationTriangleIcon } from '@fluxui-dev/react/icons';
import type { ReadError } from './types';

/** Why Spinto couldn't read the store, and what to check, in place of what it couldn't show. */
export function ReadErrorCallout({ error }: { error: ReadError }) {
    return (
        <Callout color="amber" icon={ExclamationTriangleIcon} data-read-error={error.kind}>
            <Callout.Heading>{error.title}</Callout.Heading>
            <Callout.Text>{error.hint}</Callout.Text>
            {error.missing.length > 0 && (
                <ul className="mt-1 flex flex-wrap gap-1.5" aria-label="Missing columns">
                    {error.missing.map((column) => (
                        <li key={column} className="rounded bg-white/70 px-1.5 py-0.5 font-mono text-xs dark:bg-black/20">
                            {column}
                        </li>
                    ))}
                </ul>
            )}
        </Callout>
    );
}

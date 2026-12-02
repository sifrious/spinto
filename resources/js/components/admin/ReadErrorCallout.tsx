import { Callout } from '@fluxui-dev/react';
import { ExclamationTriangleIcon } from '@fluxui-dev/react/icons';
import type { ReadError } from './types';

/** Why Spinto couldn't read the store, and what to check, in place of the list it couldn't show. */
export function ReadErrorCallout({ error }: { error: ReadError }) {
    return (
        <Callout color="amber" icon={ExclamationTriangleIcon} data-read-error="">
            <Callout.Heading>{error.title}</Callout.Heading>
            <Callout.Text>{error.hint}</Callout.Text>
            <details className="text-sm text-(--callout-text)">
                <summary className="cursor-pointer font-medium select-none">What the store said</summary>
                <pre className="mt-2 overflow-x-auto rounded-md bg-white/60 p-3 font-mono text-xs whitespace-pre-wrap text-zinc-800 dark:bg-black/20 dark:text-zinc-200">{error.message}</pre>
            </details>
        </Callout>
    );
}

import { Fragment, type ReactNode } from 'react';

/** A reason as the server words it, lower case and unpunctuated, as a sentence: `no cloud connection` → `No cloud connection.` */
export function sentence(reason: string): string {
    const text = reason.trim();

    return text === '' ? text : `${text.charAt(0).toUpperCase()}${text.slice(1)}${/[.!?]$/.test(text) ? '' : '.'}`;
}

/** Text with `backticked` names set in code, as Spinto's reasons and descriptions write them. */
export function withCode(text: string): ReactNode {
    return text.split('`').map((part, index) =>
        index % 2 === 1 ? (
            <code key={index} className="rounded bg-zinc-100 px-1 py-px font-mono text-[0.8125rem] text-zinc-800 dark:bg-white/10 dark:text-zinc-100">
                {part}
            </code>
        ) : (
            <Fragment key={index}>{part}</Fragment>
        ),
    );
}

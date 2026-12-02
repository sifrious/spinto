import { Button, toast, Tooltip } from '@fluxui-dev/react';
import { CheckIcon, ClipboardDocumentIcon } from '@fluxui-dev/react/icons';
import { Link } from '@inertiajs/react';
import { useEffect, useRef, useState, type ComponentPropsWithoutRef } from 'react';
import { cn } from './cn';

/** Monospaced text: identifiers, tokens, step names as the runtime stores them. */
export function Mono({ className, ...props }: ComponentPropsWithoutRef<'span'>) {
    return <span {...props} className={cn('font-mono text-[0.8125rem] tabular-nums', className)} />;
}

/**
 * The shortened form of an identifier. A UUIDv7 keeps its first eight characters, which a run ID search matches as a
 * prefix, and its last four, which are random: runs started in the same minute share their first eight.
 */
export function shorten(value: string): string {
    if (/^[0-9a-f]{8}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{12}$/i.test(value)) return `${value.slice(0, 8)}…${value.slice(-4)}`;

    return value.length > 20 ? `${value.slice(0, 12)}…${value.slice(-4)}` : value;
}

export type IdentifierProps = {
    value: string;
    /** Links the identifier, such as a run ID to its run. */
    href?: string;
    /** What the identifier is, for the copy button's name: "Copy run ID". */
    label?: string;
    /** Shows the whole value instead of the shortened one, selected whole with one click. */
    full?: boolean;
    copyable?: boolean;
    className?: string;
};

/** A monospaced identifier: shortened, with the full value on hover and a button that copies it. */
export function Identifier({ value, href, label = 'ID', full = false, copyable = true, className }: IdentifierProps) {
    const shown = full ? value : shorten(value);
    const text = (
        <>
            <span aria-hidden={shown !== value ? true : undefined} className={full ? 'select-all' : undefined}>
                {shown}
            </span>
            {shown !== value && <span className="sr-only">{value}</span>}
        </>
    );

    const content = href ? (
        <Link href={href} className="rounded-sm text-zinc-900 underline-offset-4 hover:underline dark:text-white">
            {text}
        </Link>
    ) : (
        <span>{text}</span>
    );

    return (
        <span className={cn('inline-flex items-center gap-1', className)} data-identifier={value}>
            <Mono>{shown === value ? content : <Tooltip content={<span className="font-mono">{value}</span>}>{content}</Tooltip>}</Mono>
            {copyable && <CopyButton value={value} label={`Copy ${label}`} />}
        </span>
    );
}

/** Copies text, falling back to a selected textarea where the Clipboard API isn't allowed, such as over plain HTTP. */
export async function copyText(text: string): Promise<boolean> {
    try {
        if (navigator.clipboard && window.isSecureContext) {
            await navigator.clipboard.writeText(text);

            return true;
        }
    } catch {
        // Fall through to the textarea.
    }

    const area = document.createElement('textarea');

    area.value = text;
    area.setAttribute('readonly', '');
    area.style.position = 'fixed';
    area.style.opacity = '0';
    document.body.appendChild(area);
    area.select();

    try {
        return document.execCommand('copy');
    } catch {
        return false;
    } finally {
        area.remove();
    }
}

/** An icon button that copies `value`. It says "Copied" when it has, and how to copy by hand when the browser refuses. */
export function CopyButton({ value, label }: { value: string; label: string }) {
    const [copied, setCopied] = useState(false);
    const timer = useRef<ReturnType<typeof setTimeout>>(undefined);

    useEffect(() => () => clearTimeout(timer.current), []);

    const copy = async () => {
        clearTimeout(timer.current);

        if (await copyText(value)) {
            setCopied(true);
            timer.current = setTimeout(() => setCopied(false), 1500);
        } else {
            setCopied(false);
            toast('Copy failed', 'Select the text and copy it by hand.', { variant: 'warning' });
        }
    };

    return (
        <>
            <Button
                variant="subtle"
                size="xs"
                square
                icon={copied ? CheckIcon : ClipboardDocumentIcon}
                aria-label={label}
                tooltip={copied ? 'Copied' : label}
                onClick={(event) => {
                    event.stopPropagation();
                    void copy();
                }}
                className="text-zinc-400 dark:text-zinc-500"
            />
            <span role="status" className="sr-only">
                {copied ? 'Copied' : ''}
            </span>
        </>
    );
}

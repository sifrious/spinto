import { CopyButton } from './CopyButton';

/** A monospaced identifier with a copy button. The whole value is always selectable. */
export function Identifier({ value, label = 'Copy ID', className = '' }: { value: string; label?: string; className?: string }) {
    return (
        <span className={`inline-flex min-w-0 items-center gap-1 ${className}`}>
            <code className="min-w-0 truncate font-mono text-xs text-zinc-600 select-all dark:text-zinc-300" title={value}>
                {value}
            </code>
            <CopyButton text={value} label={label} />
        </span>
    );
}

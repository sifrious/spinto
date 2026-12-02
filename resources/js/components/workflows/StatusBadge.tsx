import { Badge } from '@fluxui-dev/react';
import type { Tone } from '../../contracts/spinto';
import { toneColor, toneDot } from './status';

/** A status word in a badge coloured by its tone. The word is always there; the colour only adds to it. */
export function StatusBadge({ tone, label, size = 'sm' }: { tone: Tone; label: string; size?: 'sm' | 'base' | 'lg' }) {
    return (
        <Badge size={size} color={toneColor[tone]} data-tone={tone}>
            {label}
        </Badge>
    );
}

/** A dot and a word, for dense places such as graph nodes. */
export function StatusWord({ tone, label, className = '' }: { tone: Tone; label: string; className?: string }) {
    return (
        <span className={`inline-flex items-center gap-1.5 ${className}`} data-tone={tone}>
            <span aria-hidden="true" className={`size-1.5 shrink-0 rounded-full ${toneDot[tone]}`} />
            <span>{label}</span>
        </span>
    );
}

import { Callout } from '../../kit';
import { InformationCircleIcon } from '../../kit/icons';
import type { ReadBound } from '../../contracts/spinto';
import { withCode } from '../ui';

/** What a limit left out of a list or a count, so a shortened one never reads as the whole. Nothing when nothing was. */
export function BoundsNotice({ bounds = [], className }: { bounds?: ReadBound[]; className?: string }) {
    const cut = bounds.filter((bound) => bound.completeness !== 'complete');

    if (cut.length === 0) return null;

    return (
        <Callout variant="secondary" icon={InformationCircleIcon} heading="Not everything was read" className={className} data-bounds>
            <ul className="space-y-1 text-sm text-zinc-600 dark:text-zinc-300">
                {cut.map((bound) => (
                    <li key={`${bound.id} ${bound.reason}`} data-bound={bound.id}>
                        <span className="font-medium text-zinc-800 dark:text-zinc-100">{bound.label}:</span> {withCode(bound.reason ?? 'a limit cut this read.')}
                    </li>
                ))}
            </ul>
        </Callout>
    );
}

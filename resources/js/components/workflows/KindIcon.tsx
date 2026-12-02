import {
    BoltIcon,
    ClockIcon,
    EllipsisHorizontalIcon,
    FlagIcon,
    InboxArrowDownIcon,
    PauseCircleIcon,
    PlayIcon,
    QuestionMarkCircleIcon,
} from '@fluxui-dev/react/icons';
import type { EntryKind, GraphNodeKind } from '../../contracts/spinto';

const icons = {
    step: BoltIcon,
    sleep: ClockIcon,
    wait: PauseCircleIcon,
    inbox: InboxArrowDownIcon,
    unrecognized: QuestionMarkCircleIcon,
    start: PlayIcon,
    end: FlagIcon,
    frontier: EllipsisHorizontalIcon,
} as const;

/** The icon for an entry or graph node kind. Decorative: the kind word always sits beside it. */
export function KindIcon({ kind, className = 'size-4' }: { kind: EntryKind | GraphNodeKind; className?: string }) {
    const Icon = icons[kind];

    return <Icon variant="micro" aria-hidden="true" className={className} />;
}

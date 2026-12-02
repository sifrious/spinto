import {
    Bars3BottomLeftIcon,
    ChartBarIcon,
    CheckBadgeIcon,
    CircleStackIcon,
    ClockIcon,
    CommandLineIcon,
    Cog6ToothIcon,
    CpuChipIcon,
    DocumentTextIcon,
    ExclamationCircleIcon,
    ExclamationTriangleIcon,
    InboxStackIcon,
    PauseCircleIcon,
    QueueListIcon,
    RectangleGroupIcon,
    RectangleStackIcon,
    ServerStackIcon,
    Squares2X2Icon,
} from '@fluxui-dev/react/icons';
import type { IconComponent } from '@fluxui-dev/react';

/**
 * The Heroicons a `NavigationItem` may name. Only these are bundled: importing every icon by name would ship all
 * three hundred of them. An unknown name falls back to a neutral square.
 */
const icons: Record<string, IconComponent> = {
    'squares-2x2': Squares2X2Icon,
    'queue-list': QueueListIcon,
    'exclamation-triangle': ExclamationTriangleIcon,
    'pause-circle': PauseCircleIcon,
    'rectangle-stack': RectangleStackIcon,
    'chart-bar': ChartBarIcon,
    'circle-stack': CircleStackIcon,
    clock: ClockIcon,
    'command-line': CommandLineIcon,
    'cog-6-tooth': Cog6ToothIcon,
    'document-text': DocumentTextIcon,
    'inbox-stack': InboxStackIcon,
    'exclamation-circle': ExclamationCircleIcon,
    'rectangle-group': RectangleGroupIcon,
    'cpu-chip': CpuChipIcon,
    'bars-3-bottom-left': Bars3BottomLeftIcon,
    'check-badge': CheckBadgeIcon,
    'server-stack': ServerStackIcon,
};

export function navigationIcon(name: string): IconComponent {
    return (Object.hasOwn(icons, name) ? icons[name] : undefined) ?? Squares2X2Icon;
}

import {
    ChartBarIcon,
    CircleStackIcon,
    ClockIcon,
    CommandLineIcon,
    Cog6ToothIcon,
    DocumentTextIcon,
    ExclamationTriangleIcon,
    InboxStackIcon,
    PauseCircleIcon,
    QueueListIcon,
    RectangleStackIcon,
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
};

export function navigationIcon(name: string): IconComponent {
    return (Object.hasOwn(icons, name) ? icons[name] : undefined) ?? Squares2X2Icon;
}

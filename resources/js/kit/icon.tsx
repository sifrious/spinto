import type { ComponentType, SVGProps } from 'react';
import { cn } from './utils';

/** Heroicons' four drawings: outline and solid at 24px, mini at 20px, micro at 16px. */
export type IconVariant = 'outline' | 'solid' | 'mini' | 'micro';

export type IconProps = Omit<SVGProps<SVGSVGElement>, 'ref'> & { variant?: IconVariant; title?: string };

/** An icon Spinto's components accept: one of the icons in ./icons, which take a `variant`. */
export type IconComponent = ComponentType<IconProps>;

type Drawing = ComponentType<Omit<SVGProps<SVGSVGElement>, 'ref'> & { title?: string }>;

const sizes: Record<IconVariant, string> = {
    outline: 'size-6',
    solid: 'size-6',
    mini: 'size-5',
    micro: 'size-4',
};

/** One icon from a Heroicon's four drawings. The `variant` picks the drawing and its default size; `className` can resize it. */
export function heroicon(drawings: Record<IconVariant, Drawing>, name: string): IconComponent {
    function HeroIcon({ variant = 'outline', className, ...props }: IconProps) {
        const known: IconVariant = Object.hasOwn(drawings, variant) ? variant : 'outline';
        const Drawing = drawings[known];

        return <Drawing aria-hidden="true" data-slot="icon" {...props} className={cn('shrink-0', sizes[known], className)} />;
    }

    HeroIcon.displayName = name;

    return HeroIcon;
}

/** Renders an icon component with a variant, for components that take an icon as a prop. */
export function Icon({ icon: Component, ...props }: IconProps & { icon: IconComponent }) {
    return <Component {...props} />;
}

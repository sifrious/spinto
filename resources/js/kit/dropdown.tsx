import { Menu } from '@base-ui/react/menu';
import { createContext, useContext } from 'react';
import type { ReactElement, ReactNode } from 'react';
import { Icon, type IconComponent } from './icon';
import { cn } from './utils';

type DropdownProps = { align?: 'start' | 'center' | 'end'; position?: 'top' | 'bottom'; children: ReactNode } & Record<`data-${string}`, string | undefined>;

// The menu's placement, from Dropdown to its Menu part.
const Placement = createContext<{ align: 'start' | 'center' | 'end'; side: 'top' | 'bottom' }>({ align: 'start', side: 'bottom' });

/** A menu of actions behind a trigger, on Base UI's Menu: arrow keys move, Enter picks, Escape closes. */
export function Dropdown({ align = 'start', position = 'bottom', children, ...data }: DropdownProps) {
    return (
        <span className="contents" {...data}>
            <Placement.Provider value={{ align, side: position }}>
                <Menu.Root>{children}</Menu.Root>
            </Placement.Provider>
        </span>
    );
}

function DropdownTrigger({ children }: { children: ReactElement }) {
    return <Menu.Trigger render={children as ReactElement<Record<string, unknown>>} />;
}

function DropdownMenu({ className, children }: { className?: string; children: ReactNode }) {
    const { align, side } = useContext(Placement);

    return (
        <Menu.Portal>
            <Menu.Positioner align={align} side={side} sideOffset={4} className="z-50">
                <Menu.Popup
                    data-ui-menu=""
                    className={cn(
                        'min-w-48 rounded-lg border border-zinc-200 bg-white p-[.3125rem] shadow-xs outline-none dark:border-zinc-600 dark:bg-zinc-700',
                        'transition-[opacity,scale] data-ending-style:scale-95 data-ending-style:opacity-0 data-starting-style:scale-95 data-starting-style:opacity-0',
                        className,
                    )}
                >
                    {children}
                </Menu.Popup>
            </Menu.Positioner>
        </Menu.Portal>
    );
}

function DropdownItem({ icon, onClick, children }: { icon?: IconComponent; onClick?: () => void; children: ReactNode }) {
    return (
        <Menu.Item
            onClick={onClick}
            data-ui-menu-item=""
            className="flex w-full cursor-pointer items-center gap-2 rounded-md px-2 py-1.5 text-start text-sm font-medium text-zinc-800 outline-none select-none data-highlighted:bg-zinc-50 dark:text-white dark:data-highlighted:bg-zinc-600"
        >
            {icon && <Icon icon={icon} variant="mini" className="text-zinc-400 dark:text-white/60" />}
            {children}
        </Menu.Item>
    );
}

Dropdown.Trigger = DropdownTrigger;
Dropdown.Menu = DropdownMenu;
Dropdown.Item = DropdownItem;

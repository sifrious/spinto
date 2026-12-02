import { router, usePage } from '@inertiajs/react';
import { useEffect, useSyncExternalStore } from 'react';
import type { ComponentPropsWithRef, ReactNode } from 'react';
import { Button } from './button';
import { Icon, type IconComponent } from './icon';
import { XMarkIcon } from './icons';
import { Anchor } from './link';
import { cn, isEmpty, type Color } from './utils';

/*
 * The app's frame: a sidebar that stays in view beside the page from 1024px up, and below that slides in over the page
 * from the header's menu button. Whether it is open on a small screen is kept here, so the toggle in the header and
 * the close button in the sidebar share it without a provider.
 */
let open = false;
const listeners = new Set<() => void>();

function setOpen(next: boolean) {
    open = next;
    listeners.forEach((listener) => listener());
}

function useOpen() {
    return useSyncExternalStore(
        (listener) => {
            listeners.add(listener);

            return () => listeners.delete(listener);
        },
        () => open,
        () => false,
    );
}

export type SidebarProps = ComponentPropsWithRef<'div'> & { sticky?: boolean; collapsible?: 'mobile' };

export function Sidebar({ sticky = true, collapsible: _collapsible, className, children, ...props }: SidebarProps) {
    const isOpen = useOpen();

    // A visit to another page, or Escape, closes the slid-in sidebar.
    useEffect(() => router.on('navigate', () => setOpen(false)), []);
    useEffect(() => {
        if (!isOpen) return;

        const onKey = (event: KeyboardEvent) => {
            if (event.key === 'Escape') setOpen(false);
        };
        document.addEventListener('keydown', onKey);

        return () => document.removeEventListener('keydown', onKey);
    }, [isOpen]);

    return (
        <>
            {isOpen && <div aria-hidden="true" className="fixed inset-0 z-30 bg-black/10 lg:hidden dark:bg-black/40" onClick={() => setOpen(false)} />}
            <div
                {...props}
                id="ui-sidebar"
                data-ui-sidebar=""
                data-open={isOpen ? '' : undefined}
                className={cn(
                    'flex w-64 shrink-0 flex-col gap-4 overflow-y-auto p-4',
                    // Small screens: off the page's edge, and out of the tab order, until the menu button opens it.
                    'max-lg:fixed max-lg:inset-y-0 max-lg:start-0 max-lg:z-40 max-lg:transition-[translate,visibility]',
                    'max-lg:invisible max-lg:-translate-x-full max-lg:data-open:visible max-lg:data-open:translate-x-0 rtl:max-lg:translate-x-full',
                    sticky && 'lg:sticky lg:top-0 lg:h-dvh',
                    className,
                )}
            >
                {children}
            </div>
        </>
    );
}

function SidebarHeader({ className, ...props }: ComponentPropsWithRef<'div'>) {
    return <div {...props} className={cn('flex min-h-10 items-center justify-between gap-2', className)} />;
}

/** The button inside the sidebar that closes it on a small screen. */
function SidebarCollapse({ className, tooltip = 'Close menu' }: { className?: string; tooltip?: string }) {
    return <Button variant="ghost" size="sm" square icon={XMarkIcon} aria-label={tooltip} className={className} onClick={() => setOpen(false)} />;
}

/** The header's button that opens the sidebar on a small screen. */
function SidebarToggle({ icon, inset, className, ...props }: { icon: IconComponent; inset?: 'left' | 'right'; className?: string; 'aria-label'?: string }) {
    const isOpen = useOpen();

    return (
        <Button
            variant="ghost"
            size="sm"
            square
            icon={icon}
            inset={inset}
            aria-expanded={isOpen}
            aria-controls="ui-sidebar"
            className={cn('lg:hidden', className)}
            onClick={() => setOpen(!isOpen)}
            {...props}
        />
    );
}

function SidebarNav({ className, ...props }: ComponentPropsWithRef<'nav'>) {
    return <nav {...props} className={cn('flex flex-col', className)} />;
}

function SidebarGroup({ heading, className, children, ...props }: ComponentPropsWithRef<'div'> & { heading?: ReactNode }) {
    return (
        <div {...props} className={cn('flex flex-col gap-0.5', className)}>
            {!isEmpty(heading) && <div className="px-3 pb-1 text-sm leading-6">{heading}</div>}
            {children}
        </div>
    );
}

function samePath(url: string, href: string) {
    const trim = (value: string) => value.replace(/\/+$/, '');
    const path = trim(url.split(/[?#]/)[0] ?? '');
    const target = trim(href.split(/[?#]/)[0] ?? '');

    return path === target || path.startsWith(`${target}/`);
}

export type SidebarItemProps = { href: string; icon?: IconComponent; current?: boolean; badge?: ReactNode; children: ReactNode };

/** One page in the sidebar. It is marked current when the page's URL is its `href` or under it, unless `current` says otherwise. */
function SidebarItem({ href, icon, current, badge, children }: SidebarItemProps) {
    const { url } = usePage();
    const isCurrent = current ?? samePath(url, href);

    return (
        <Anchor
            href={href}
            aria-current={isCurrent ? 'page' : undefined}
            data-ui-sidebar-item=""
            data-current={isCurrent ? '' : undefined}
            className={cn(
                'flex h-8 items-center gap-3 rounded-lg border border-transparent px-3 text-sm font-medium text-zinc-500 dark:text-white/80',
                'hover:bg-zinc-800/5 hover:text-zinc-800 dark:hover:bg-white/[7%] dark:hover:text-white',
                'data-current:border-zinc-200 data-current:bg-white data-current:text-(--color-accent-content) data-current:shadow-xs',
                'dark:data-current:border-transparent dark:data-current:bg-white/[7%] dark:data-current:text-(--color-accent-content)',
            )}
        >
            {icon && <Icon icon={icon} variant="outline" className="size-4" />}
            <span className="flex-1 truncate">{children}</span>
            {badge}
        </Anchor>
    );
}

function SidebarSpacer() {
    return <div className="flex-1" />;
}

Sidebar.Header = SidebarHeader;
Sidebar.Collapse = SidebarCollapse;
Sidebar.Toggle = SidebarToggle;
Sidebar.Nav = SidebarNav;
Sidebar.Group = SidebarGroup;
Sidebar.Item = SidebarItem;
Sidebar.Spacer = SidebarSpacer;

const navBadgeColors: Record<Color, string> = {
    zinc: 'bg-zinc-400/15 text-zinc-700 dark:bg-white/10 dark:text-zinc-200',
    sky: 'bg-sky-400/20 text-sky-800 dark:bg-sky-400/40 dark:text-sky-200',
    green: 'bg-green-400/20 text-green-800 dark:bg-green-400/40 dark:text-green-200',
    amber: 'bg-amber-400/25 text-amber-800 dark:bg-amber-400/40 dark:text-amber-200',
    red: 'bg-red-400/20 text-red-700 dark:bg-red-400/40 dark:text-red-200',
    indigo: 'bg-indigo-400/20 text-indigo-700 dark:bg-indigo-400/40 dark:text-indigo-200',
};

/** A count at the end of a sidebar item, such as the failures that need attention. */
function NavlistBadge({ color = 'zinc', children }: { color?: Color; children: ReactNode }) {
    return <span className={cn('rounded-sm px-1.5 py-px text-xs font-medium tabular-nums', navBadgeColors[color])}>{children}</span>;
}

export const Navlist = { Badge: NavlistBadge };

/** The bar across the top of the page below 1024px, with the menu button. */
export function Header({ className, ...props }: ComponentPropsWithRef<'header'>) {
    return <header {...props} data-ui-header="" className={cn('flex min-h-14 items-center px-4 sm:px-6', className)} />;
}

/** The page's column beside the sidebar. */
export function Main({ className, ...props }: ComponentPropsWithRef<'div'>) {
    return <div {...props} data-ui-main="" className={cn('flex-1', className)} />;
}

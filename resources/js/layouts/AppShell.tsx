import { Header, Main, Navlist, Radio, Sidebar, Tooltip, useAppearance, type Appearance } from '../kit';
import { Bars2Icon, ComputerDesktopIcon, LockClosedIcon, MoonIcon, SunIcon } from '../kit/icons';
import { Link, usePage } from '@inertiajs/react';
import type { ReactNode } from 'react';
import type { NavigationItem, Panel, SharedProps } from '../contracts/spinto';
import { toneColor } from '../components/ui';
import { navigationIcon } from './navigationIcons';

/**
 * Every Spinto page's frame: a sidebar on desktop, which becomes an off-canvas menu behind a header below 1024px.
 * It is Inertia's default layout (see app.tsx), so it stays mounted from page to page: the sidebar keeps its scroll
 * position and the appearance switch its focus.
 */
export default function AppShell({ children }: { children: ReactNode }) {
    const { props, url } = usePage<SharedProps>();
    const panel = props.spinto;

    return (
        <div className="min-h-dvh bg-white text-zinc-800 lg:grid lg:grid-cols-[auto_minmax(0,1fr)] dark:bg-zinc-900 dark:text-zinc-200">
            <a
                href="#content"
                className="sr-only rounded-md bg-white px-3 py-2 text-sm font-medium text-zinc-900 shadow-sm ring-1 ring-zinc-200 focus:not-sr-only focus:fixed focus:start-3 focus:top-3 focus:z-50 dark:bg-zinc-800 dark:text-white dark:ring-zinc-700"
            >
                Skip to content
            </a>

            <Sidebar
                sticky
                collapsible="mobile"
                role="complementary"
                aria-label="Sidebar"
                className="border-e border-zinc-200 bg-zinc-50 lg:self-start dark:border-zinc-800 dark:bg-zinc-950"
            >
                <Sidebar.Header>
                    <Brand panel={panel} />
                    <Sidebar.Collapse className="lg:hidden" tooltip="Close menu" />
                </Sidebar.Header>

                <Sidebar.Nav aria-label="Spinto" className="gap-4">
                    {navigationSections(panel.navigation).map((section, index) =>
                        section.group ? (
                            <Sidebar.Group
                                key={section.group}
                                // A heading lighter than this would fall short of AA on the sidebar's background.
                                heading={<span className="text-zinc-500 dark:text-zinc-400">{section.group}</span>}
                                role="group"
                                aria-label={section.group}
                            >
                                {section.items.map((item) => (
                                    <NavigationLink key={item.key} item={item} panel={panel} url={url} />
                                ))}
                            </Sidebar.Group>
                        ) : (
                            <Sidebar.Group key={`items-${index}`}>
                                {section.items.map((item) => (
                                    <NavigationLink key={item.key} item={item} panel={panel} url={url} />
                                ))}
                            </Sidebar.Group>
                        ),
                    )}
                </Sidebar.Nav>

                <Sidebar.Spacer />

                <div className="flex flex-col gap-3 px-1">
                    <AppearanceSwitch />
                    <div className="flex items-center justify-between gap-2 px-1 text-xs text-zinc-500 dark:text-zinc-400">
                        {panel.readOnly && <ReadOnly />}
                        <Tooltip content="The version of the records Spinto shows, the same in its pages and its MCP tools.">
                            <span className="font-mono">{panel.contractVersion}</span>
                        </Tooltip>
                    </div>
                </div>
            </Sidebar>

            <Header className="border-b border-zinc-200 bg-zinc-50 lg:hidden dark:border-zinc-800 dark:bg-zinc-950">
                <Sidebar.Toggle icon={Bars2Icon} inset="left" aria-label="Open menu" />
                <div className="ms-2">
                    <Brand panel={panel} />
                </div>
            </Header>

            <Main className="min-w-0 px-4 py-6 sm:px-6 lg:px-10 lg:py-8">
                <main id="content" tabIndex={-1} className="mx-auto w-full max-w-[90rem] outline-none">
                    {children}
                </main>
            </Main>
        </div>
    );
}

/** One page in the sidebar, with its icon and, when it has one, the count that needs attention. */
function NavigationLink({ item, panel, url }: { item: NavigationItem; panel: Panel; url: string }) {
    return (
        <Sidebar.Item
            href={item.href}
            icon={navigationIcon(item.icon)}
            // The overview's href is the panel's root, which would otherwise match every page under it.
            current={item.href === panel.path ? samePath(url, panel.path) : undefined}
            badge={
                item.badge ? (
                    <Navlist.Badge color={toneColor[item.badge.tone]}>
                        {item.badge.count}
                        <span className="sr-only"> {item.badge.tone === 'danger' ? 'need attention' : ''}</span>
                    </Navlist.Badge>
                ) : undefined
            }
        >
            {item.label}
        </Sidebar.Item>
    );
}

/**
 * The navigation as the sidebar lists it: runs of adjacent items that share a group, in the server's order. An item
 * without a group is listed on its own, between the groups around it, as Filament lists ungrouped items.
 */
export function navigationSections(items: NavigationItem[]): Array<{ group: string | null; items: NavigationItem[] }> {
    const sections: Array<{ group: string | null; items: NavigationItem[] }> = [];

    for (const item of items) {
        const group = item.group ?? null;
        const last = sections.at(-1);

        if (last && last.group === group) last.items.push(item);
        else sections.push({ group, items: [item] });
    }

    return sections;
}

function Brand({ panel }: { panel: Panel }) {
    return (
        <Link href={panel.path || '/'} className="flex h-10 min-w-0 items-center gap-2 rounded-lg px-2" aria-label={`${panel.brand}, overview`}>
            <BrandMark />
            <span className="truncate text-[0.9375rem] font-semibold tracking-tight text-zinc-900 dark:text-white">{panel.brand}</span>
        </Link>
    );
}

/** Spinto's mark: a turn, nearly complete, in the accent colour. */
export function BrandMark() {
    return (
        <svg viewBox="0 0 24 24" className="size-6 shrink-0" aria-hidden="true">
            <rect width="24" height="24" rx="6" className="fill-(--color-accent)" />
            <path d="M12 6.5a5.5 5.5 0 1 1-5.5 5.5" fill="none" strokeWidth="2" strokeLinecap="round" className="stroke-(--color-accent-foreground)" />
            <circle cx="6.5" cy="8.75" r="1.5" className="fill-(--color-accent-foreground)" />
        </svg>
    );
}

function ReadOnly() {
    return (
        <Tooltip
            content={
                <span className="block max-w-56 font-normal">
                    Spinto only reads the workflow store. Retry, cancel and resume a run from the command line, such as{' '}
                    <code className="font-mono">workflow:retry</code>.
                </span>
            }
        >
            <span className="inline-flex items-center gap-1 font-medium" data-read-only="">
                <LockClosedIcon variant="micro" className="size-3.5" aria-hidden="true" />
                Read-only
            </span>
        </Tooltip>
    );
}

const appearances: Array<{ value: Appearance; label: string; icon: typeof SunIcon }> = [
    { value: 'light', label: 'Light', icon: SunIcon },
    { value: 'dark', label: 'Dark', icon: MoonIcon },
    { value: 'system', label: 'System', icon: ComputerDesktopIcon },
];

/** Light, dark, or the operating system's choice, remembered in this browser. */
function AppearanceSwitch() {
    const { appearance, setAppearance } = useAppearance();

    return (
        <Radio.Group variant="segmented" size="sm" value={appearance} onValueChange={(value) => setAppearance(value as Appearance)} aria-label="Appearance">
            {appearances.map(({ value, label, icon }) => (
                <Radio key={value} value={value} icon={icon} className="px-2">
                    <span className="sr-only">{label}</span>
                </Radio>
            ))}
        </Radio.Group>
    );
}

function samePath(url: string, path: string): boolean {
    const trim = (value: string) => value.replace(/\/+$/, '');

    return trim(url.split(/[?#]/)[0] ?? '') === trim(path);
}

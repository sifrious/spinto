import { createContext, useContext } from 'react';
import type { ComponentPropsWithRef, ComponentType } from 'react';
import { isInApp } from './utils';

export type AnchorProps = ComponentPropsWithRef<'a'> & { href: string };

/** The router's link component, such as Inertia's `Link`, which UiProvider sets. Without one, links are plain anchors. */
export const RouterLink = createContext<ComponentType<AnchorProps> | undefined>(undefined);

/**
 * A link that the router follows when it stays inside the app, and a plain anchor otherwise: another origin, a
 * fragment, a new tab, or a download.
 */
export function Anchor({ href, target, download, ...props }: AnchorProps) {
    const Link = useContext(RouterLink);
    const plain = Link === undefined || (target !== undefined && target !== '_self') || (download !== undefined && download !== false) || !isInApp(href);

    if (plain) return <a href={href} target={target} download={download} {...props} />;

    return <Link href={href} {...props} />;
}

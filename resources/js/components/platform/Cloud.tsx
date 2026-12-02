import { Button, Callout, Heading, Text } from '@fluxui-dev/react';
import { ArrowTopRightOnSquareIcon, CloudIcon } from '@fluxui-dev/react/icons';
import type { Known } from '../../contracts/spinto';
import { externalHref, Mono } from '../ui';
import type { CloudLink, Platform } from './types';

/** What Laravel Cloud manages for an application, so Spinto links to it instead of copying it (SPEC R51). */
const owned = ['Failed jobs on managed queues', 'Logs', 'Queue workers and their charts'];

/** A link into Laravel Cloud, which opens in a new tab and says so. */
export function CloudButton({ link, children = 'Open Laravel Cloud' }: { link: CloudLink; children?: string }) {
    const href = externalHref(link.url);

    if (href === null) return null;

    return (
        <Button href={href} target="_blank" rel="noopener noreferrer" size="sm" variant="primary" iconTrailing={ArrowTopRightOnSquareIcon} data-cloud-link={link.url}>
            {children}
            <span className="sr-only"> (opens in a new tab)</span>
        </Button>
    );
}

/**
 * The environment page's note that Laravel Cloud owns some of what a developer looks for: shown only when the
 * application runs on Cloud, with the signals that say so and a link to Cloud's own pages.
 */
export function CloudOwned({ platform }: { platform: Platform }) {
    if (platform.kind !== 'laravelCloud') return null;

    return (
        <section
            aria-labelledby="cloud-owned"
            className="rounded-xl border border-zinc-200 bg-zinc-50 p-5 sm:p-6 dark:border-zinc-700 dark:bg-zinc-800/40"
            data-cloud-owned=""
        >
            <div className="flex flex-col gap-4 sm:flex-row sm:items-start">
                <span className="flex size-9 shrink-0 items-center justify-center rounded-lg bg-white text-zinc-600 ring-1 ring-zinc-200 dark:bg-zinc-900 dark:text-zinc-300 dark:ring-zinc-700" aria-hidden="true">
                    <CloudIcon className="size-5" />
                </span>
                <div className="min-w-0 flex-1 space-y-4">
                    <div>
                        <Heading id="cloud-owned" level={2} size="lg">
                            Owned by Laravel Cloud
                        </Heading>
                        <Text className="mt-1 max-w-2xl">
                            This application runs on Laravel Cloud
                            {platform.signals.length > 0 && (
                                <>
                                    {' '}
                                    (<Mono>{platform.signals.join(', ')}</Mono>)
                                </>
                            )}
                            . Cloud keeps these itself, so Spinto links to them instead of showing a copy.
                        </Text>
                    </div>
                    <ul className="grid gap-x-6 gap-y-1.5 text-sm font-medium text-zinc-900 sm:grid-cols-3 dark:text-white" aria-label="What Laravel Cloud keeps">
                        {owned.map((what) => (
                            <li key={what} className="flex items-baseline gap-2">
                                <span aria-hidden="true" className="size-1.5 shrink-0 translate-y-[-0.1rem] rounded-full bg-zinc-400 dark:bg-zinc-500" />
                                {what}
                            </li>
                        ))}
                    </ul>
                    <CloudDestination cloud={platform.cloud} />
                </div>
            </div>
        </section>
    );
}

function CloudDestination({ cloud }: { cloud: Known<CloudLink> }) {
    if (cloud.state !== 'value') {
        return <p className="text-sm text-zinc-500 dark:text-zinc-400">{'reason' in cloud ? cloud.reason : 'Spinto has no link into Laravel Cloud.'}</p>;
    }

    const link = cloud.value;

    return (
        <div className="flex flex-wrap items-center gap-x-4 gap-y-2">
            <CloudButton link={link} />
            <span className="text-sm text-zinc-600 dark:text-zinc-300">{link.label}</span>
            {!link.configured && (
                <p className="w-full text-xs text-zinc-500 dark:text-zinc-400">
                    This opens Cloud’s front page. Set <Mono>SPINTO_CLOUD_URL</Mono> to the environment’s own page in Cloud to open it directly.
                </p>
            )}
        </div>
    );
}

/**
 * A pointer from one of Spinto's lists to the part Laravel Cloud keeps instead, such as the managed queues' failed
 * jobs. Nothing shows when the application has nothing on Cloud.
 */
export function CloudPointer({ cloud, heading, body }: { cloud: Known<CloudLink>; heading: string; body: string }) {
    if (cloud.state !== 'value') return null;

    return (
        <Callout variant="secondary" icon={CloudIcon} heading={heading} actions={<CloudButton link={cloud.value}>Open in Laravel Cloud</CloudButton>} data-cloud-pointer="">
            <Callout.Text>
                {body} {cloud.value.label && <span className="text-zinc-500 dark:text-zinc-400">In Cloud: {cloud.value.label}.</span>}
            </Callout.Text>
        </Callout>
    );
}

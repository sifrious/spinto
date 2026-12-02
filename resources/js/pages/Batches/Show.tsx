import { Button, Heading, Text } from '@fluxui-dev/react';
import { ArrowLeftIcon } from '@fluxui-dev/react/icons';
import { Head, usePage } from '@inertiajs/react';
import type { ReactNode } from 'react';
import { ReadErrorCallout, useLiveReload, type Outcome } from '../../components/admin';
import { BatchDetailView } from '../../components/queues/Batches';
import { ConnectionStatus } from '../../components/ui';
import type { BatchDetail, SharedProps } from '../../contracts/spinto';

/** The props `src/dashboard/handlers/queues.rs` renders. */
export type BatchPageProps = {
    id: string;
    pollSeconds: number;
    detail: Outcome<BatchDetail | null>;
};

/** One batch: its state, counts, member jobs and commands. An unfinished batch re-reads itself while open. */
export default function BatchShow({ id, pollSeconds, detail }: BatchPageProps) {
    const base = usePage<SharedProps>().props.spinto.path;
    const running = detail.state === 'ok' && detail.value?.batch.state === 'inProgress';
    const live = useLiveReload(['detail'], running ? pollSeconds : 0);

    if (detail.state === 'error') {
        return (
            <Gone base={base} title="Spinto couldn’t read the batch">
                <ReadErrorCallout error={detail.error} />
            </Gone>
        );
    }

    if (detail.value === null) {
        return (
            <Gone base={base} title="Batch not found">
                <Text>
                    No batch has the ID <code className="font-mono break-all">{id}</code>. It may never have existed, or <code className="font-mono">queue:prune-batches</code>{' '}
                    removed it.
                </Text>
            </Gone>
        );
    }

    const name = detail.value.batch.name.state === 'value' ? detail.value.batch.name.value : 'Batch';

    return (
        <>
            <Head title={`${name} · Spinto`} />
            <BatchDetailView
                detail={detail.value}
                base={base}
                connection={<ConnectionStatus state={live.state} updatedAt={live.updatedAt} intervalSeconds={live.intervalSeconds} reason={live.reason} />}
            />
        </>
    );
}

function Gone({ base, title, children }: { base: string; title: string; children: ReactNode }) {
    return (
        <div className="mx-auto w-full max-w-3xl space-y-4 py-10" data-missing="">
            <Head title={`${title} · Spinto`} />
            <Heading size="xl" level={1}>
                {title}
            </Heading>
            {children}
            <Button href={`${base}/batches`} icon={ArrowLeftIcon} variant="outline" size="sm">
                All batches
            </Button>
        </div>
    );
}

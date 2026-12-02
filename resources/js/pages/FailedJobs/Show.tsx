import { Button, Heading, Text } from '@fluxui-dev/react';
import { ArrowLeftIcon } from '@fluxui-dev/react/icons';
import { Head, usePage } from '@inertiajs/react';
import type { ReactNode } from 'react';
import { ReadErrorCallout, type Outcome } from '../../components/admin';
import { FailedJobDetail } from '../../components/queues/FailedJobs';
import type { FailedJob, SharedProps } from '../../contracts/spinto';

/** The props `src/dashboard/handlers/queues.rs` renders. */
export type FailedJobPageProps = {
    /** The `failed_jobs.id` from the URL. */
    id: string;
    job: Outcome<FailedJob | null>;
};

/** One failed job: its error, its redacted payload, and the commands that retry or delete it. */
export default function FailedJobShow({ id, job }: FailedJobPageProps) {
    const base = usePage<SharedProps>().props.spinto.path;

    if (job.state === 'error') {
        return (
            <Gone base={base} title="Spinto couldn’t read the failed job">
                <ReadErrorCallout error={job.error} />
            </Gone>
        );
    }

    if (job.value === null) {
        return (
            <Gone base={base} title="Failed job not found">
                <Text>
                    The failed jobs table has no row <code className="font-mono break-all">{id}</code>. <code className="font-mono">queue:retry</code> and{' '}
                    <code className="font-mono">queue:forget</code> remove a job’s row, and <code className="font-mono">queue:prune-failed</code> removes old ones.
                </Text>
            </Gone>
        );
    }

    const name = job.value.name.state === 'value' ? job.value.name.value : 'Failed job';

    return (
        <>
            <Head title={`${name} · Spinto`} />
            <FailedJobDetail job={job.value} base={base} />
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
            <Button href={`${base}/failed-jobs`} icon={ArrowLeftIcon} variant="outline" size="sm">
                All failed jobs
            </Button>
        </div>
    );
}

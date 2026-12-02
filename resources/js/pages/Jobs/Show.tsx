import { Button, Heading, Text } from '@fluxui-dev/react';
import { ArrowLeftIcon } from '@fluxui-dev/react/icons';
import { Head, usePage } from '@inertiajs/react';
import type { ReactNode } from 'react';
import { ReadErrorCallout, useLiveReload, type Outcome } from '../../components/admin';
import { JobHistoryView } from '../../components/jobs/JobHistory';
import type { JobHistory, SharedProps } from '../../contracts/spinto';

/** The props `src/dashboard/handlers/observed.rs` renders. */
export type JobPageProps = {
    /** `connection:job_id`, or a bare job ID, from the URL. */
    job: string;
    pollSeconds: number;
    history: Outcome<JobHistory | null>;
};

/** One job's attempts, its final error and the runs it advanced, as Spinto observed them (SPEC R23, R25). */
export default function JobShow({ job, pollSeconds, history }: JobPageProps) {
    const base = usePage<SharedProps>().props.spinto.path;
    useLiveReload(['history'], pollSeconds);

    if (history.state === 'error') {
        return (
            <Gone base={base} title="Spinto couldn’t read the job’s history">
                <ReadErrorCallout error={history.error} />
            </Gone>
        );
    }

    if (history.value === null) {
        return (
            <Gone base={base} title="No attempts observed for this job">
                <Text>
                    Spinto has no attempt of <code className="font-mono break-all">{job}</code> on record. It records a job’s attempts from the moment it is
                    installed in the worker’s application, keeps them for its retention period, and never sees jobs that ran on a worker without it.
                </Text>
            </Gone>
        );
    }

    const name = history.value.name.state === 'value' ? history.value.name.value : 'Job';

    return (
        <>
            <Head title={`${name} · Spinto`} />
            <JobHistoryView history={history.value} base={base} />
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
            <Button href={`${base}/traces`} icon={ArrowLeftIcon} variant="outline" size="sm">
                All job attempts
            </Button>
        </div>
    );
}

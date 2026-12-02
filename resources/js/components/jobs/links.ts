/** A job's history page. `job` is `connection:job_id`, or a bare job ID, which the page looks up on each connection. */
export function jobHref(base: string, job: string): string {
    return `${base}/jobs/${encodeURIComponent(job)}`;
}

#!/usr/bin/env bash
# Prints each table the workflow and queue runtimes own, with its row count and a hash of its rows. Two
# runs that print the same thing mean nothing was written in between. Stop the workers first.
#
#   scripts/verify/runtime_hashes.sh <postgres url>
set -euo pipefail

for table in workflow_runs workflow_steps workflow_waits workflow_resumes workflow_attributes jobs failed_jobs job_batches job_batch_jobs; do
  psql "$1" -v ON_ERROR_STOP=1 -tAF ' ' -c "select '$table', count(*), md5(coalesce(string_agg(t::text, E'\n' order by t::text), '')) from $table t"
done

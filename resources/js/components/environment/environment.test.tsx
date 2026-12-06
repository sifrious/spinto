import { cleanup, render, screen, within } from '@testing-library/react';
import { describe, expect, it } from 'vitest';
import recorded from '../../../../tests/fixtures/capabilities.json';
import type { Capabilities } from '../../contracts/spinto';
import Environment from '../../pages/Environment';
import { readError } from '../../test/fixtures';
import { renderPage } from '../../test/render';
import { CloudOwned, CloudPointer } from '../platform/Cloud';
import type { Platform } from '../platform/types';
import { driverSizes } from '../queues/testing';
import { labelFor } from '../ui/tone';
import { capabilityGroups, flag } from './capabilities';

// The reader's output for the onboarding example's Postgres store.
const capabilities = (): Capabilities => structuredClone(recorded) as Capabilities;

/** The same deployment with a store Spinto reads one run at a time. */
const memoryStore = (): Capabilities => ({
    ...capabilities(),
    store: { name: 'memory', driver: 'memory', connection: null, tables: {} },
    listing: { state: 'unsupported', reason: 'listing runs needs the database workflow store; the store `memory` uses the `memory` driver' },
    stepOutputs: { state: 'unsupported', reason: "the `memory` store is read through `laravel::workflow::find`, which doesn't return step outputs" },
    schema: { outcome: 'notRun', missing: [], detail: "The store `memory` isn't a database store, so it has no tables to check." },
});

const rows = (value: Capabilities) => capabilityGroups(value).flatMap((group) => group.rows);
const rowOf = (value: Capabilities, key: string) => rows(value).find((row) => row.key === key)!;

describe('capability rows', () => {
    it('lists every capability the contract carries, grouped, each with a status and where it was read', () => {
        const groups = capabilityGroups(capabilities());

        expect(groups.map((group) => group.key)).toEqual(['workflows', 'store', 'queues', 'tracing', 'platform', 'access']);
        expect(rows(capabilities()).map((row) => [row.key, row.status])).toEqual([
            ['listing', 'supported'],
            ['stepOutputs', 'supported'],
            ['attemptHistory', 'limited'],
            ['runtimeEvents', 'supported'],
            ['schema', 'pass'],
            ['sizes:database', 'supported'],
            ['sizes:discard', 'unsupported'],
            ['sizes:redis', 'unsupported'],
            ['sizes:sqs', 'unsupported'],
            ['sizes:sync', 'unsupported'],
            ['failedJobs', 'supported'],
            ['cloudFailedJobs', 'unsupported'],
            ['batches', 'supported'],
            ['jobHistory', 'supported'],
            ['tracing', 'unsupported'],
            ['platform', 'unsupported'],
            ['payloads', 'limited'],
            ['readOnly', 'unsupported'],
        ]);
        expect(rows(capabilities()).every((row) => row.source !== '' && row.detail !== '')).toBe(true);
        expect(rowOf(capabilities(), 'runtimeEvents').values).toEqual(['RunCompleted', 'RunFailed', 'RunCancelled']);
        expect(rowOf(capabilities(), 'schema').values).toContain('workflow_runs');
    });

    it('words each queue capability from the queue contract, with the driver’s or the table’s reason', () => {
        expect(rowOf(capabilities(), 'sizes:database').detail).toContain('counts every pending, delayed and reserved job');
        expect(rowOf(capabilities(), 'sizes:sync')).toMatchObject({ reason: 'the `sync` driver keeps no jobs: each one runs in the process that dispatches it' });
        expect(rowOf(capabilities(), 'sizes:sync').detail).toContain('never zeros');
        expect(rowOf(capabilities(), 'failedJobs')).toMatchObject({ values: ['failed_jobs'], missing: [] });
        expect(rowOf(capabilities(), 'batches').values).toEqual(['job_batches', 'job_batch_jobs']);
        expect(rowOf(capabilities(), 'jobHistory')).toMatchObject({
            values: ['spinto_observations', 'spinto_worker_sightings'],
            source: 'spinto_observations, spinto_worker_sightings',
        });
        expect(rowOf(capabilities(), 'tracing').reason).toContain("tracing isn't configured");

        const approximate = capabilities();

        approximate.queues.sizes = [{ connection: 'cloud', driver: 'cloud', accuracy: { state: 'value', value: 'approximate' } }];
        expect(rowOf(approximate, 'sizes:cloud')).toMatchObject({ status: 'limited', label: 'Queue sizes on cloud' });

        const traced = capabilities();

        traced.queues.tracing = { state: 'value', value: 'OTEL_EXPORTER_OTLP_TRACES_ENDPOINT gives the trace exporter an endpoint.' };
        expect(rowOf(traced, 'tracing')).toMatchObject({ status: 'supported', detail: 'OTEL_EXPORTER_OTLP_TRACES_ENDPOINT gives the trace exporter an endpoint.' });
    });

    it('says when a driver hasn’t been asked or isn’t answering, instead of calling it supported', () => {
        const value = { ...capabilities(), queues: { ...capabilities().queues, sizes: driverSizes() } };

        expect(rowOf(value, 'sizes:database')).toMatchObject({ status: 'notAsked', reason: null });
        expect(rowOf(value, 'sizes:database').detail).toContain('opening Queues does');

        const sizes = driverSizes().map((size, index) => (index === 0 ? { ...size, probe: { ...size.probe!, askedAt: '2026-12-02T12:00:00Z' } } : size));
        const asking = { ...value, queues: { ...value.queues, sizes } };

        expect(rowOf(asking, 'sizes:database').detail).toContain('Spinto is asking it, and has no answer yet.');
        expect(rowOf(asking, 'sizes:database').detail).not.toContain('since the application started');
        expect(labelFor('notAsked')).toBe('No answer yet');
        expect(rowOf(value, 'sizes:sqs')).toMatchObject({ status: 'unavailable', reason: "the `sqs` driver didn't answer within 2 seconds" });
        expect(rowOf(value, 'sizes:sqs').detail).toContain('marked stale');
        expect(rowOf(value, 'sizes:cloud')).toMatchObject({ status: 'unavailable' });
        expect(rowOf(value, 'sizes:redis')).toMatchObject({ status: 'unsupported' });
    });

    it('says why an unsupported capability is unsupported, in the server’s words', () => {
        const listing = rowOf(memoryStore(), 'listing');

        expect(listing.status).toBe('unsupported');
        expect(listing.reason).toContain('needs the database workflow store');
        expect(rowOf(memoryStore(), 'stepOutputs').reason).toContain("doesn't return step outputs");
        expect(rowOf(memoryStore(), 'schema').status).toBe('notRun');
    });

    it('never reads an absence as a yes', () => {
        expect(flag({ state: 'value', value: false }, 'yes', 'no')).toEqual({ status: 'unsupported', detail: 'no', reason: null });
        expect(flag({ state: 'unknown', reason: 'odd driver' }, 'yes', 'no')).toEqual({ status: 'unknown', detail: 'no', reason: 'odd driver' });
        expect(flag({ state: 'notYet' }, 'yes', 'no').status).toBe('unsupported');
    });

    it('names values this version doesn’t know instead of guessing', () => {
        const odd = { ...capabilities(), attemptHistory: 'everyTry', payloads: 'sampled' };

        expect(rowOf(odd, 'attemptHistory')).toMatchObject({ status: 'unknown' });
        expect(rowOf(odd, 'attemptHistory').detail).toContain('everyTry');
        expect(rowOf(odd, 'payloads').detail).toContain('sampled');
    });

    it('lists the columns a failed schema check found missing', () => {
        const broken = { ...capabilities(), schema: { outcome: 'fail' as const, missing: ['workflow_runs.wake_at'], detail: 'The workflow tables are missing columns.' } };

        expect(rowOf(broken, 'schema')).toMatchObject({ status: 'fail', missing: ['workflow_runs.wake_at'] });
    });
});

describe('the environment page', () => {
    it('shows each capability with its status word, what it means and its source', () => {
        renderPage('Environment', Environment, { capabilities: { state: 'ok', value: capabilities() } }, '/spinto/environment');

        expect(screen.getByRole('heading', { level: 1, name: 'Environment' })).toBeTruthy();
        expect(screen.getByRole('heading', { level: 2, name: 'Workflows' })).toBeTruthy();

        const listing = document.querySelector('[data-capability="listing"]') as HTMLElement;

        expect(within(listing).getByRole('heading', { level: 3, name: 'Listing runs' })).toBeTruthy();
        expect(within(listing).getByText('Supported')).toBeTruthy();
        expect(listing.textContent).toContain('From config.workflow');

        const events = document.querySelector('[data-capability="runtimeEvents"]') as HTMLElement;

        expect(within(events).getByRole('list', { name: 'Runtime events: names' }).textContent).toBe('RunCompletedRunFailedRunCancelled');
        expect(within(document.querySelector('[data-capability="attemptHistory"]') as HTMLElement).getByText('Limited')).toBeTruthy();
        expect(within(document.querySelector('[data-capability="schema"]') as HTMLElement).getByText('Passed')).toBeTruthy();
    });

    it('gives the reason beside a capability this deployment lacks', () => {
        renderPage('Environment', Environment, { capabilities: { state: 'ok', value: memoryStore() } }, '/spinto/environment');

        const listing = document.querySelector('[data-capability="listing"]') as HTMLElement;

        expect(within(listing).getByText('Not supported')).toBeTruthy();
        expect(listing.querySelector('[data-reason]')?.textContent).toContain('Why: Listing runs needs the database workflow store');
        // Backticked names read as code.
        expect(listing.querySelector('[data-reason] code')?.textContent).toBe('memory');
    });

    it('says what Laravel Cloud owns, above the capabilities, only when the application runs there', () => {
        const onCloud = capabilities();

        onCloud.queues.platform = cloud;
        renderPage('Environment', Environment, { capabilities: { state: 'ok', value: onCloud } }, '/spinto/environment');

        expect(screen.getByRole('heading', { level: 2, name: 'Owned by Laravel Cloud' })).toBeTruthy();
        expect(document.querySelector('[data-capability="platform"]')?.getAttribute('data-status')).toBe('supported');
        cleanup();

        renderPage('Environment', Environment, { capabilities: { state: 'ok', value: capabilities() } }, '/spinto/environment');
        expect(document.querySelector('[data-cloud-owned]')).toBeNull();
    });

    it('explains a store it couldn’t read', () => {
        renderPage('Environment', Environment, { capabilities: readError }, '/spinto/environment');

        expect(screen.getByText(/couldn’t read runs/)).toBeTruthy();
        expect(document.querySelector('[data-capability]')).toBeNull();
    });

    it('is current in the navigation, on its own after the Workflows section', () => {
        renderPage('Environment', Environment, { capabilities: { state: 'ok', value: capabilities() } }, '/spinto/environment');

        const nav = screen.getByRole('navigation', { name: 'Spinto' });

        expect(within(nav).getByRole('link', { name: 'Environment' }).getAttribute('aria-current')).toBe('page');
    });
});

const cloud: Platform = {
    kind: 'laravelCloud',
    signals: ['LARAVEL_CLOUD=1'],
    cloud: { state: 'value', value: { url: 'https://cloud.laravel.com', configured: false, label: 'Open your application, then its environment' } },
};

describe('Laravel Cloud', () => {
    it('says what Cloud owns and links to it, only on Cloud', () => {
        const { container, rerender } = render(<CloudOwned platform={cloud} />);

        expect(screen.getByRole('heading', { name: 'Owned by Laravel Cloud' })).toBeTruthy();
        expect(screen.getByRole('list', { name: 'What Laravel Cloud keeps' }).textContent).toContain('Failed jobs on managed queues');
        expect(container.textContent).toContain('LARAVEL_CLOUD=1');

        const link = screen.getByRole('link', { name: 'Open Laravel Cloud (opens in a new tab)' });

        expect(link.getAttribute('href')).toBe('https://cloud.laravel.com');
        expect(link.getAttribute('target')).toBe('_blank');
        expect(link.getAttribute('rel')).toBe('noopener noreferrer');
        // An unconfigured link opens Cloud's front page, and the block says how to point it at the environment.
        expect(container.textContent).toContain('SPINTO_CLOUD_URL');

        rerender(<CloudOwned platform={{ ...cloud, cloud: { state: 'value', value: { url: 'https://cloud.laravel.com/acme/env/production', configured: true, label: 'Production' } } }} />);
        expect(container.textContent).not.toContain('SPINTO_CLOUD_URL');

        rerender(<CloudOwned platform={{ kind: 'selfHosted', signals: [], cloud: { state: 'unsupported', reason: 'Not on Laravel Cloud.' } }} />);
        expect(container.querySelector('[data-cloud-owned]')).toBeNull();
    });

    it('points a list at what Cloud keeps instead, and stays out of the way elsewhere', () => {
        const { container, rerender } = render(<CloudPointer cloud={cloud.cloud} heading="Failed jobs on the cloud connection are in Laravel Cloud" body="Cloud keeps its managed queues’ failed jobs." />);

        expect(screen.getByText('Failed jobs on the cloud connection are in Laravel Cloud')).toBeTruthy();
        expect(screen.getByRole('link', { name: /Open in Laravel Cloud/ }).getAttribute('href')).toBe('https://cloud.laravel.com');

        rerender(<CloudPointer cloud={{ state: 'unsupported', reason: 'No cloud connection.' }} heading="x" body="y" />);
        expect(container.querySelector('[data-cloud-pointer]')).toBeNull();
    });
});

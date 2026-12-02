import type { ReloadOptions } from '@inertiajs/core';
import { act, cleanup, fireEvent, render, screen, within } from '@testing-library/react';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import type { ReactNode } from 'react';
import type { RunDetail } from '../../../contracts/spinto';
import { observed } from '../../traces/testing';
import { formatDuration, formatOffset } from '../../ui';
import { checkedRun, completedRun, cutRun, failedRun, into, retryingRun, waitingRun } from './fixtures';
import { replaySpan, runAt } from '../replay';
import RunsShow, { type RunsShowProps } from '../../../pages/Runs/Show';

const inertia = vi.hoisted(() => ({
    start: vi.fn(),
    stop: vi.fn(),
    replace: vi.fn(),
    reload: vi.fn(),
    usePoll: vi.fn(),
}));

vi.mock('@inertiajs/react', () => ({
    usePage: () => ({ props: { spinto: { path: '/spinto' }, errors: {} } }),
    usePoll: (...args: unknown[]) => {
        inertia.usePoll(...args);

        return { start: inertia.start, stop: inertia.stop, polling: false };
    },
    router: { replace: inertia.replace, reload: inertia.reload },
    Head: () => null,
    Link: ({ href, children, className }: { href: string; children: ReactNode; className?: string }) => (
        <a href={href} className={className}>
            {children}
        </a>
    ),
}));

function props(detail: RunDetail | null, overrides: Partial<RunsShowProps> = {}): RunsShowProps {
    return { runId: detail?.run.id ?? 'missing', detail, selected: null, unknownEntry: null, missing: null, pollMs: 5000, ...overrides };
}

/** The reload options the page last handed to `usePoll`. */
function pollOptions(): ReloadOptions {
    const calls = inertia.usePoll.mock.calls;
    const options = calls[calls.length - 1]![1] as () => ReloadOptions;

    return options();
}

// jsdom has no ResizeObserver; Base UI's popups watch their size with one.
globalThis.ResizeObserver ??= class {
    observe() {}
    unobserve() {}
    disconnect() {}
} as unknown as typeof ResizeObserver;

const node = (id: string) => [...document.querySelectorAll<HTMLButtonElement>('[data-graph] [data-node]')].find((element) => element.dataset.node === id) ?? null;

beforeEach(() => {
    Object.values(inertia).forEach((mock) => mock.mockReset());
});

afterEach(() => {
    cleanup();
    vi.useRealTimers();
    // @ts-expect-error jsdom has no matchMedia; some tests add one.
    delete window.matchMedia;
});

/** How long the completed run's provisioning took, as the page words it. */
function provisioned(): string {
    const { durationMs } = completedRun().entries.find((entry) => entry.id === 'step:provision workspace')!;

    return formatDuration(durationMs.state === 'value' ? durationMs.value : 0);
}

describe('a completed run', () => {
    it('shows the header: workflow, ID, status, times, attributes', () => {
        render(<RunsShow {...props(completedRun())} />);

        expect(screen.getByRole('heading', { level: 1 }).textContent).toBe('customers.onboard');
        expect(screen.getAllByText(completedRun().run.id).length).toBeGreaterThan(0);
        expect(document.querySelector('header [data-spinto-tone="success"]')?.textContent).toBe('Completed');
        expect(screen.getByText(formatDuration(completedRun().run.durationMs))).toBeTruthy();
        expect(within(screen.getByRole('list', { name: 'Attributes' })).getAllByRole('listitem').map((item) => item.textContent)).toEqual([
            'customer1',
            'phaseonboarded',
            'planteam',
        ]);
    });

    it('shows retry and cancel as disabled, each naming the exact command', () => {
        render(<RunsShow {...props(completedRun())} />);

        const actions = screen.getByRole('group', { name: 'Run actions, read-only' });
        const retry = within(actions).getByRole('button', { name: /Retry/ });
        const cancel = within(actions).getByRole('button', { name: /Cancel/ });

        expect(retry.getAttribute('aria-disabled')).toBe('true');
        expect(cancel.getAttribute('aria-disabled')).toBe('true');
        expect(retry.getAttribute('data-cli')).toBe(`workflow:retry ${completedRun().run.id}`);
        expect(retry.getAttribute('data-applies')).toBe('false');
        expect([...document.querySelectorAll('[data-slot="tooltip-popup"], [role="tooltip"]')].map((tip) => tip.textContent)).toEqual(
            expect.arrayContaining([`Spinto is read-only. Run workflow:retry ${completedRun().run.id}`]),
        );
        expect(document.body.textContent).toContain(`Spinto is read-only. Run workflow:retry ${completedRun().run.id}`);
        expect(document.body.textContent).toContain(`Spinto is read-only. Run workflow:cancel ${completedRun().run.id}`);
    });

    it('flags fixture data loudly, and only fixture data', () => {
        const { unmount } = render(<RunsShow {...props(completedRun())} />);

        expect(document.querySelector('[data-fixture-banner]')).toBeNull();
        expect(document.querySelector('[data-inspector] [data-fixture]')).toBeNull();
        unmount();

        const fixture = completedRun();

        fixture.run.provenance.source = 'fixture';
        render(<RunsShow {...props(fixture)} />);

        expect(document.querySelector('[data-fixture-banner]')?.textContent).toContain('Fixture data, not a workflow store');
        expect(document.querySelector('[data-inspector] [data-fixture]')).toBeTruthy();
    });

    it('shows the evidence checks with their outcomes and where each record came from', () => {
        render(<RunsShow {...props(completedRun())} />);

        const checks = document.querySelector('[data-inspector] [data-checks]')!;

        expect(checks.textContent).toContain('PassedAgrees with the runtime');
        expect(checks.textContent).toContain('PassedStore schema');
        expect(document.querySelector('[data-provenance]')?.textContent).toContain('workflow_runs');
        expect(document.querySelector('[data-provenance]')?.textContent).toContain('workflow store');
    });

    it('draws every node, stacks the parallel steps, and ends at the end node', () => {
        render(<RunsShow {...props(completedRun())} />);

        const nodes = [...document.querySelectorAll('[data-graph] [data-node]')].map((element) => element.getAttribute('data-node'));

        expect(nodes).toHaveLength(11);
        expect(nodes).toContain('run:end');
        expect(nodes).not.toContain('run:frontier');
        expect(node('step:create billing profile')!.style.left).toBe(node('step:reserve subdomain')!.style.left);
        // The node's name is its visible text, in order, with the kind and try count spelled out.
        // The name is the node's own text, with the kind and try count spelled out. Each part is its own element, so
        // a space can come before a comma; speech ignores it.
        expect(screen.getByRole('button', { name: new RegExp(`^step, provision workspace ?, Completed ?, 3 tries ?, ${provisioned()}$`) })).toBe(node('step:provision workspace'));
    });

    it('lists the timeline with machine-readable times and duration captions, and no invented gaps', () => {
        render(<RunsShow {...props(completedRun())} />);

        const timeline = screen.getByRole('list', { name: 'Timeline' });

        expect(timeline.querySelector(`time[datetime="${into(completedRun(), 0)}"]`)).toBeTruthy();
        expect(timeline.querySelectorAll('[data-entry]')).toHaveLength(9);
        expect(timeline.querySelector('[data-gap]')).toBeNull();
        expect(timeline.textContent).toContain(`${provisioned()} across 3 tries, including the backoff waits between them`);
        expect(timeline.textContent).toContain('Slept 10.0s of a scheduled 10.0s');
        expect(timeline.textContent).toContain('Resumed after 1.0s, before its 7d 0h timeout');
        expect(timeline.textContent).toContain(formatOffset(Date.parse(completedRun().entries[0]!.startedAt) - Date.parse(completedRun().run.createdAt)));
    });

    it('does not poll a run that has ended', () => {
        render(<RunsShow {...props(completedRun())} />);

        expect(inertia.start).not.toHaveBeenCalled();
        expect(inertia.stop).toHaveBeenCalled();
        expect(document.querySelector('[data-connection]')?.getAttribute('data-connection')).toBe('final');
    });

    it('shows the run in the inspector when nothing is selected, with redacted input marked', () => {
        render(<RunsShow {...props(completedRun())} />);

        const inspector = document.querySelector('[data-inspector="run"]')!;

        expect(inspector.querySelector('[data-redacted="/billing_token"]')?.textContent).toContain('redacted');
        expect(inspector.textContent).toContain("Hidden by Spinto's payload policy");
        expect(inspector.textContent).toContain('1 value redacted');
        const { input } = completedRun();
        expect(inspector.textContent).toContain(`${input.state === 'value' ? input.value.bytes : 0} B stored`);
    });
});

describe('selecting an entry', () => {
    it('inspects it, keeps the selection in the URL without reloading props, and clears on Escape', () => {
        render(<RunsShow {...props(completedRun())} />);

        fireEvent.click(node('step:provision workspace')!);

        const inspector = document.querySelector('[data-inspector="entry"]')!;

        expect(inspector.querySelector('h2')?.textContent).toBe('provision workspace');
        expect(inertia.replace).toHaveBeenCalledWith(
            expect.objectContaining({ url: expect.stringContaining('?entry=step:provision%20workspace'), preserveState: true, preserveScroll: true }),
        );
        expect(inertia.reload).not.toHaveBeenCalled();
        expect(node('step:provision workspace')!.getAttribute('aria-pressed')).toBe('true');
        expect(document.querySelector('[data-timeline] [data-entry="step:provision workspace"]')?.getAttribute('data-selected')).toBe('true');

        fireEvent.keyDown(document.body, { key: 'Escape' });

        expect(document.querySelector('[data-inspector="run"]')).toBeTruthy();
        expect(inertia.replace).toHaveBeenLastCalledWith(expect.objectContaining({ url: expect.not.stringContaining('entry=') }));
    });

    it('says which tries the runtime did not record, and why', () => {
        // Spinto observed none of this run's tries.
        render(<RunsShow {...props(checkedRun(), { selected: 'step:provision workspace' })} />);

        const attempts = document.querySelector('[data-attempts]')!;

        expect(attempts.querySelectorAll('[data-attempt]')).toHaveLength(3);
        expect(attempts.querySelectorAll('[data-known="unsupported"]').length).toBe(4);
        expect(attempts.textContent).toContain("the runtime keeps only the latest failed try's error");
        expect(document.body.textContent).toContain("A try interrupted by a crashed or stopped worker isn't counted");
        expect(document.body.textContent).toContain('Spans all 3 tries, including the backoff waits between them.');
    });

    it('opens on the entry a link points at', () => {
        render(<RunsShow {...props(completedRun(), { selected: 'step:build welcome pack' })} />);

        expect(document.querySelector('[data-inspector="entry"] h2')?.textContent).toBe('build welcome pack');
    });

    it('tells a JSON null output apart from no output', () => {
        const { unmount } = render(<RunsShow {...props(completedRun(), { selected: 'step:create billing profile' })} />);

        expect(document.querySelector('[data-json-tree]')?.textContent).toBe('null');
        expect(document.body.textContent).toContain('The stored value is JSON null');
        unmount();

        render(<RunsShow {...props(completedRun(), { selected: 'sleep:cooling-off period' })} />);

        expect(document.querySelector('[data-payload="none"]')?.textContent).toContain('A sleep has no output.');
    });

    it('moves through the graph with the arrow keys and selects with Enter', () => {
        render(<RunsShow {...props(completedRun())} />);

        const start = node('run:start')!;

        start.focus();
        fireEvent.keyDown(start, { key: 'ArrowRight' });

        expect(document.activeElement).toBe(node('step:validate customer'));

        fireEvent.keyDown(document.activeElement!, { key: 'ArrowRight' });
        fireEvent.keyDown(document.activeElement!, { key: 'ArrowRight' });
        fireEvent.keyDown(document.activeElement!, { key: 'ArrowDown' });

        expect(document.activeElement).toBe(node('step:reserve subdomain'));

        fireEvent.click(document.activeElement!);

        expect(document.querySelector('[data-inspector="entry"] h2')?.textContent).toBe('reserve subdomain');
    });

    it('moves through the timeline with the arrow keys', () => {
        render(<RunsShow {...props(completedRun(), { selected: 'step:create account' })} />);

        const button = document.querySelector<HTMLButtonElement>('[data-timeline] [data-entry="step:create account"] button')!;

        button.focus();
        fireEvent.keyDown(button, { key: 'ArrowDown' });

        expect(document.activeElement?.closest('[data-entry]')?.getAttribute('data-entry')).toBe('step:create billing profile');
    });

    it('offers the same graph as an ordered list', () => {
        render(<RunsShow {...props(completedRun())} />);

        fireEvent.click(screen.getByRole('button', { name: 'List' }));

        const list = screen.getByRole('list', { name: 'Execution order' });

        expect(list.tagName).toBe('OL');
        expect(list.querySelectorAll('[data-node]')).toHaveLength(11);
        expect(list.textContent).toContain('These 2 overlapped in time:');
    });

    it('warns when a link points at an entry the run does not have', () => {
        render(<RunsShow {...props(completedRun(), { unknownEntry: 'step:charge card' })} />);

        expect(document.querySelector('[data-unknown-entry]')?.textContent).toContain('step:charge card');
    });
});

describe('replaying a run (SPEC R90)', () => {
    const replay = () => fireEvent.click(screen.getByRole('button', { name: 'Replay' }));
    const next = () => fireEvent.click(screen.getByRole('button', { name: 'Next recorded moment' }));
    const timelineEntries = () => [...document.querySelectorAll<HTMLElement>('[data-timeline] [data-entry]')].map((entry) => entry.dataset.entry);

    it('draws the graph and timeline as they stood at each recorded moment, then the run as read', () => {
        render(<RunsShow {...props(completedRun())} />);
        replay();

        expect(screen.getByRole('button', { name: 'Replay' }).getAttribute('aria-pressed')).toBe('true');
        expect(node('run:frontier')).toBeTruthy();
        expect(node('step:validate customer')).toBeNull();
        expect(timelineEntries()).toEqual([]);
        expect(document.body.textContent).toContain('+0.000s: Run created.');
        expect(document.body.textContent).toContain('at ×4 speed');
        // What the replay doesn't move says so: the header and the inspector.
        expect(document.querySelectorAll('[data-as-read]')).toHaveLength(2);
        expect(document.body.textContent).toContain('The run’s header, the inspector and Job attempts, each marked “As read”, show the run as Spinto read it.');

        next();

        expect(node('step:validate customer')).toBeTruthy();
        expect(node('step:create account')).toBeNull();
        expect(timelineEntries()).toEqual(['step:validate customer']);
        expect(document.body.textContent).toContain('Reached validate customer.');

        const slider = screen.getByRole('slider', { name: 'Recorded moment' });

        fireEvent.change(slider, { target: { value: slider.getAttribute('max') } });

        expect(node('run:end')).toBeTruthy();
        expect(document.body.textContent).toContain('the run as read.');

        replay();

        expect(screen.queryByRole('group', { name: 'Replay controls' })).toBeNull();
        expect(document.querySelector('[data-as-read]')).toBeNull();
    });

    it('plays at the speed on screen, waiting the real time between moments divided by it', () => {
        vi.useFakeTimers();
        render(<RunsShow {...props(completedRun())} />);
        replay();
        fireEvent.click(screen.getByRole('button', { name: 'Speed ×1' }));
        fireEvent.click(screen.getByRole('button', { name: 'Play' }));

        // From the run's creation to the first entry it reached, at ×1.
        const { run, entries } = completedRun();
        const apart = Date.parse(entries[0]!.startedAt) - Date.parse(run.createdAt);
        act(() => vi.advanceTimersByTime(apart - 5));
        expect(node('step:validate customer')).toBeNull();
        act(() => vi.advanceTimersByTime(10));
        expect(node('step:validate customer')).toBeTruthy();

        fireEvent.click(screen.getByRole('button', { name: 'Pause' }));
        act(() => vi.advanceTimersByTime(60_000));
        expect(node('step:create account')).toBeNull();
    });

    it('keeps one selection across the replayed graph, the timeline and the inspector', () => {
        render(<RunsShow {...props(completedRun())} />);
        replay();
        next();
        fireEvent.click(node('step:validate customer')!);

        expect(node('step:validate customer')!.getAttribute('aria-pressed')).toBe('true');
        expect(document.querySelector('[data-timeline] [data-entry="step:validate customer"]')?.getAttribute('data-selected')).toBe('true');
        expect(document.querySelector('[data-inspector="entry"] h2')?.textContent).toBe('validate customer');
    });

    it('doesn’t play under reduced motion; the reader steps instead (R91)', () => {
        window.matchMedia = ((query: string) => ({
            matches: query === '(prefers-reduced-motion: reduce)',
            media: query,
            addEventListener: () => {},
            removeEventListener: () => {},
        })) as unknown as typeof window.matchMedia;
        render(<RunsShow {...props(completedRun())} />);
        replay();

        expect((screen.getByRole('button', { name: 'Play' }) as HTMLButtonElement).disabled).toBe(true);
        expect(document.body.textContent).toContain('Playback is off because your system asks for reduced motion');
    });
});

describe('a waiting run', () => {
    it('ends the graph at the frontier, which never guesses the next step', () => {
        render(<RunsShow {...props(waitingRun())} />);

        const frontier = node('run:frontier')!;

        expect(frontier.textContent).toMatch(/next step unknown/i);
        expect(document.querySelectorAll('[data-graph] [data-node]')).toHaveLength(7);
        expect(document.querySelector('header [data-status="awaitingResume"]')?.textContent).toBe('Awaiting resume (status waiting)');
    });

    it("doesn't announce a run error for a run that simply hasn't finished", () => {
        render(<RunsShow {...props(waitingRun())} />);

        expect(document.querySelector('[data-inspector="run"]')?.textContent).not.toContain('Run error');
    });

    it('shows timestamps inside the reader\'s sentences as times', () => {
        const detail = waitingRun();
        const reached = detail.timeline.find((event) => event.entryId === 'wait:customers.3.approval' && event.kind === 'entryReached')!;

        reached.detail = 'Times out at 2026-12-09T03:58:25.67658Z.';
        render(<RunsShow {...props(detail)} />);

        const row = document.querySelector('[data-timeline] [data-entry="wait:customers.3.approval"] [data-event="entryReached"]')!;

        expect(row.textContent).not.toContain('2026-12-09T03:58:25.67658Z');
        expect(row.querySelector('time[datetime="2026-12-09T03:58:25.676Z"]')).toBeTruthy();
    });

    it('explains the frontier when selected', () => {
        render(<RunsShow {...props(waitingRun(), { selected: 'run:frontier' })} />);

        expect(document.querySelector('[data-inspector="frontier"]')?.textContent).toContain('The next step is unknown.');
    });

    it('shows the wait: token, since, scheduled timeout, no resume yet', () => {
        const detail = waitingRun();
        const { wakeAt } = detail.entries[4]!;
        render(<RunsShow {...props(detail, { selected: 'wait:customers.3.approval' })} />);

        const inspector = document.querySelector('[data-inspector="entry"]')!;

        expect(inspector.textContent).toContain('customers.3.approval');
        expect(inspector.textContent).toContain('scheduled');
        expect(inspector.querySelector(`time[datetime="${new Date(Date.parse(wakeAt.state === 'value' ? wakeAt.value : '')).toISOString()}"]`)).toBeTruthy();
        expect(inspector.textContent).toContain('Read from workflow_waits, which holds a token while the run owns it.');
    });

    it('polls while the run is unfinished, for the detail and attempts props only, pausing in the background', () => {
        render(<RunsShow {...props(waitingRun())} />);

        expect(inertia.start).toHaveBeenCalled();

        const [interval, , options] = inertia.usePoll.mock.calls[0]!;

        expect(interval).toBe(5000);
        expect(options).toMatchObject({ autoStart: false, background: 'pause' });
        expect(pollOptions()).toMatchObject({ only: ['detail', 'attempts'], preserveUrl: true });
    });

    it('marks the page stale on failure, backs off, and recovers', () => {
        render(<RunsShow {...props(waitingRun())} />);

        act(() => {
            pollOptions().onStart?.({} as never);
            pollOptions().onNetworkError?.(new Error('offline') as never);
            pollOptions().onFinish?.({} as never);
        });

        expect(document.querySelector('[data-connection]')?.getAttribute('data-connection')).toBe('stale');
        expect(document.body.textContent).toContain('The server could not be reached.');
        expect(pollOptions().onBefore?.({} as never)).toBe(false);

        act(() => {
            screen.getByRole('button', { name: /Retry now/ }).click();
        });

        expect(inertia.reload).toHaveBeenCalledWith(expect.objectContaining({ only: ['detail', 'attempts'] }));

        act(() => {
            pollOptions().onSuccess?.({} as never);
        });

        expect(document.querySelector('[data-connection]')?.getAttribute('data-connection')).toBe('fresh');
    });

    it('stops polling and says so when the run disappears from the store', () => {
        render(<RunsShow {...props(waitingRun())} />);

        act(() => {
            pollOptions().onHttpException?.({ status: 404 } as never);
        });

        expect(document.querySelector('[data-connection]')?.getAttribute('data-connection')).toBe('gone');
        expect(inertia.stop).toHaveBeenCalled();
        expect(document.querySelector('[data-graph]')).toBeTruthy();
    });
});

describe('live refresh', () => {
    it('stops and reads as final when a refresh brings the run to its end, even if success is reported after', () => {
        const { rerender } = render(<RunsShow {...props(retryingRun())} />);

        expect(document.querySelector('[data-connection]')?.getAttribute('data-connection')).toBe('fresh');

        rerender(<RunsShow {...props(completedRun())} />);

        act(() => {
            pollOptions().onSuccess?.({} as never);
        });

        expect(document.querySelector('[data-connection]')?.getAttribute('data-connection')).toBe('final');
        expect(inertia.stop).toHaveBeenCalled();
    });

    it('keeps the same nodes on an unchanged refresh and marks nothing as changed', () => {
        const first = waitingRun();
        const { rerender } = render(<RunsShow {...props(first)} />);
        const before = node('wait:customers.3.approval');
        const since = first.entries[4]!.startedAt;
        const again = waitingRun();

        expect(before).not.toBeNull();

        again.run.durationMs += 5000;
        again.run.provenance.readAt = new Date(Date.parse(since) + 75_500).toISOString();
        rerender(<RunsShow {...props(again)} />);

        expect(node('wait:customers.3.approval')).toBe(before);
        expect(document.querySelectorAll('[data-changed]')).toHaveLength(0);
        // Elapsed times still follow the latest read.
        expect(screen.getByRole('list', { name: 'Timeline' }).textContent).toContain('Waiting 1m 15s so far');
    });

    it('marks entries that appeared or changed, then lets the highlight go', () => {
        vi.useFakeTimers();

        const { rerender } = render(<RunsShow {...props(retryingRun())} />);

        rerender(<RunsShow {...props(completedRun())} />);

        const changed = [...document.querySelectorAll('[data-graph] [data-changed]')].map((element) => element.getAttribute('data-node'));

        expect(changed).toEqual(expect.arrayContaining(['step:provision workspace', 'step:build welcome pack', 'run:end']));
        expect(changed).not.toContain('step:validate customer');

        act(() => {
            vi.advanceTimersByTime(2000);
        });

        expect(document.querySelectorAll('[data-changed]')).toHaveLength(0);
    });
});

describe('a step waiting out its backoff', () => {
    it('shows the failed try, its error, and the next try as scheduled', () => {
        const detail = retryingRun();

        vi.useFakeTimers({ toFake: ['Date'], now: Date.parse(into(detail, 4.5)) });
        render(<RunsShow {...props(detail, { selected: 'step:provision workspace' })} />);

        expect(document.querySelector('header [data-spinto-tone="warning"]')?.textContent).toContain('Retry scheduled');
        expect(document.querySelector('[data-error]')?.textContent).toContain('the provisioning API answered 503 (controlled failure 1 of 2)');
        expect(document.querySelector('[data-attempt="1"]')?.textContent).toContain('Failed, will retry');
        expect(document.querySelector('[data-attempt="1"]')?.textContent).toContain("the runtime doesn't record when a failed try ended");
        expect(document.querySelector('[data-timeline] [data-scheduled]')?.textContent).toContain('scheduled');
        expect(document.querySelector('header [data-scheduled]')?.getAttribute('data-scheduled')).toBe('scheduled');
        expect(node('run:frontier')).not.toBeNull();
    });

    it('marks the next try overdue once its time passes without the store recording it', () => {
        vi.useFakeTimers({ toFake: ['Date'], now: Date.parse(into(retryingRun(), 125.5)) });
        render(<RunsShow {...props(retryingRun(), { selected: 'step:provision workspace' })} />);

        expect(document.querySelector('[data-timeline] [data-scheduled]')?.textContent).toContain('overdue');
        expect(document.querySelector('header [data-scheduled]')?.textContent).toBe('was due 1 minute ago');
        expect(document.querySelector('[data-attempt="1"]')?.textContent).toContain('was due 1 minute ago');
    });

    it('shows the last error escaped', () => {
        const detail = retryingRun();
        const provision = detail.entries[5]!;

        provision.error = { state: 'value', value: { message: '<img src=x onerror=alert(1)> failed\nsecond line', firstLine: '<img src=x onerror=alert(1)> failed' } };

        render(<RunsShow {...props(detail, { selected: provision.id })} />);

        const error = document.querySelector('[data-error]')!;

        expect(error.querySelector('img')).toBeNull();
        expect(error.textContent).toContain('<img src=x onerror=alert(1)> failed');
        expect(error.querySelector('pre')?.textContent).toBe('<img src=x onerror=alert(1)> failed\nsecond line');
        expect(document.body.textContent).toContain("The runtime keeps the last failed try's error only.");
    });
});

describe('a failed run', () => {
    it('leads with the failure, links to the failing step, and offers the retry command', () => {
        render(<RunsShow {...props(failedRun())} />);

        expect(document.querySelector('header [data-spinto-tone="danger"]')?.textContent).toBe('Failed');
        expect(document.querySelector('header')?.textContent).toContain('No query results for model `Customer` with the key `2`.');
        expect(document.querySelector('[data-cli^="workflow:retry"]')?.getAttribute('data-applies')).toBe('true');
        expect(document.querySelector('[data-cli^="workflow:cancel"]')?.getAttribute('data-applies')).toBe('false');

        fireEvent.click(screen.getByRole('button', { name: 'Inspect validate customer' }));

        expect(document.querySelector('[data-inspector="entry"] h2')?.textContent).toBe('validate customer');
        expect(document.querySelector('[data-error]')?.textContent).toContain('No query results');
    });
});

describe('a store Spinto reads through the runtime API', () => {
    it('says which values the runtime does not record, instead of showing nothing', () => {
        const detail = completedRun();

        for (const entry of detail.entries) {
            entry.output = { state: 'unsupported', reason: 'the memory store keeps no step outputs Spinto can read' };
            entry.provenance = { ...entry.provenance, source: 'runtimeApi', table: null };
        }

        render(<RunsShow {...props(detail, { selected: 'step:create account' })} />);

        const output = document.querySelector('[data-payload="unsupported"]')!;

        expect(output.textContent).toContain('not recorded by the runtime');
        expect(output.textContent).toContain('the memory store keeps no step outputs Spinto can read');
        expect(document.querySelector('[data-provenance]')?.textContent).toContain('runtime API');
    });
});

describe('a store Spinto cannot read', () => {
    it('explains the problem in a callout instead of failing, and does not poll', () => {
        render(
            <RunsShow
                {...props(null, {
                    runId: completedRun().run.id,
                    unreadable: {
                        kind: 'schema',
                        title: 'The workflow tables are missing what Spinto reads',
                        hint: "Run the application's migrations, then reload.",
                        missing: ['workflow_steps.wake_at'],
                    },
                })}
            />,
        );

        expect(screen.getByRole('heading', { level: 1 }).textContent).toBe("Spinto couldn't read the workflow store");
        expect(document.querySelector('[data-unreadable="schema"]')?.textContent).toContain('The workflow tables are missing what Spinto reads');
        expect(document.querySelector('[data-unreadable="schema"]')?.textContent).toContain("Run the application's migrations, then reload.");
        expect(within(screen.getByRole('list', { name: 'Missing columns' })).getByText('workflow_steps.wake_at')).toBeTruthy();
        expect(inertia.start).not.toHaveBeenCalled();
    });

    it('marks an open page stale, not broken, when the store stops answering', () => {
        render(<RunsShow {...props(waitingRun())} />);

        act(() => {
            pollOptions().onHttpException?.({ status: 503 } as never);
        });

        expect(document.querySelector('[data-connection]')?.getAttribute('data-connection')).toBe('stale');
        expect(document.body.textContent).toContain("The workflow store can't be read right now (503).");
        expect(document.querySelector('[data-graph]')).toBeTruthy();
    });
});

describe('on a phone', () => {
    beforeEach(() => {
        window.matchMedia = ((query: string) => ({
            matches: false,
            media: query,
            addEventListener: () => {},
            removeEventListener: () => {},
        })) as unknown as typeof window.matchMedia;
    });

    it('stacks the run details under the timeline and inspects entries in a sheet', () => {
        render(<RunsShow {...props(completedRun())} />);

        expect(screen.getByRole('heading', { name: 'Run details' })).toBeTruthy();
        expect(screen.queryByRole('complementary', { name: 'Inspector' })).toBeNull();

        fireEvent.click(node('step:provision workspace')!);

        expect(screen.getByRole('dialog').textContent).toContain('provision workspace');
    });
});

describe('a missing run', () => {
    it('explains a malformed ID without asking the store', () => {
        render(<RunsShow {...props(null, { runId: '42', missing: 'malformed' })} />);

        expect(screen.getByRole('heading', { level: 1 }).textContent).toBe("That isn't a run ID");
        expect(inertia.start).not.toHaveBeenCalled();
    });

    it('explains an absent run', () => {
        render(<RunsShow {...props(null, { runId: '01a234c7-65e3-7c96-8b40-f1ee6d1bd59f', missing: 'absent' })} />);

        expect(screen.getByRole('heading', { level: 1 }).textContent).toBe('Run not found');
        expect(document.body.textContent).toContain('01a234c7-65e3-7c96-8b40-f1ee6d1bd59f');
    });
});

describe('a run Spinto observed', () => {
    it('draws its job attempts as a waterfall that shares the selection with the graph, and links each job to its history', () => {
        render(<RunsShow {...props(observed.run(), { attempts: { state: 'ok', value: observed.tree() } })} />);

        const section = screen.getByRole('region', { name: 'Job attempts' });
        const tries = within(section).getAllByRole('button', { name: /^provision workspace ?, try \d$/ });

        fireEvent.click(tries[0]!);

        expect(node('step:provision workspace')!.getAttribute('aria-pressed')).toBe('true');
        expect(document.querySelector('[data-inspector="entry"] h2')?.textContent).toBe('provision workspace');
        expect(tries.every((button) => button.getAttribute('aria-pressed') === 'true')).toBe(true);

        fireEvent.click(node('step:send welcome email')!);
        expect(within(section).getByRole('button', { name: /^send welcome email ?, try 1$/ }).getAttribute('aria-pressed')).toBe('true');

        const job = observed.tree().jobAttempts[0]!.attempt;

        expect(job.state).toBe('value');
        expect(within(section).getAllByRole('link')[0]!.getAttribute('href')).toBe(`/spinto/jobs/${encodeURIComponent(job.state === 'value' ? job.value.job : '')}`);
    });

    it('says why the attempts couldn’t be read, and leaves the rest of the run as it is', () => {
        render(
            <RunsShow
                {...props(observed.run(), {
                    attempts: { state: 'error', error: { kind: 'storeError', title: 'Spinto couldn’t read the run’s job attempts', hint: 'Run migrate.', missing: [] } },
                })}
            />,
        );

        expect(within(screen.getByRole('region', { name: 'Job attempts' })).getByText('Spinto couldn’t read the run’s job attempts')).toBeTruthy();
        expect(document.querySelector('[data-graph]')).toBeTruthy();
    });
});

describe('the run’s facts', () => {
    it('shows six of them, each with its own word, whatever the run’s status', () => {
        render(<RunsShow {...props(completedRun())} />);

        const strip = screen.getByRole('region', { name: 'Evidence' });
        const facts = [...strip.querySelectorAll('[data-fact]')].map((fact) => [fact.querySelector('dt')!.textContent, fact.querySelector('dd')!.textContent]);

        expect(facts.map(([label]) => label)).toEqual(['Execution', 'Completeness', 'Observation', 'Reconciliation', 'Snapshot', 'Behaviors']);
        expect(facts[0]![1]).toBe('Completed');
        expect(facts[1]![1]).toBe('Complete');
        expect(facts[3]![1]).toBe('Agrees');
        expect(facts[4]![1]).toMatch(/^Over /);
        expect(facts[5]![1]).toBe('Not run');
        // Why each reads as it does is in the run's details.
        expect(document.querySelector('[data-run-facts-list]')?.textContent).toContain(completedRun().facts.snapshot.detail);
    });

    it('never calls an observation complete', () => {
        const detail = completedRun();

        Object.assign(detail.facts.observation, { availability: 'available', completeness: 'complete' });
        render(<RunsShow {...props(detail)} />);

        expect(document.querySelector('[data-fact="observation"] dd')?.textContent).toBe('No known gaps');
    });
});

describe('a journal longer than Spinto reads', () => {
    it('says what is missing beside the facts, in the graph and on the timeline', () => {
        render(<RunsShow {...props(cutRun())} />);

        expect(document.querySelector('[data-fact="evidence"] dd')?.textContent).toBe('Partial');
        expect(document.querySelector('[data-fact="execution"] dd')?.textContent).toBe('Completed');
        expect(screen.getByRole('list', { name: 'What is missing' }).textContent).toContain("3 earlier entries weren't read");
        expect(node('run:unread')?.textContent).toContain("3 earlier entries weren't read");
        expect(node('run:end')).not.toBeNull();
        expect(screen.getByRole('list', { name: 'Timeline' }).textContent).toContain("3 earlier entries weren't read");
    });

    it('draws no quiet stretch: an entry it didn’t read may have been running', () => {
        const detail = cutRun();

        detail.entries = detail.entries.slice(-1);
        render(<RunsShow {...props(detail)} />);

        expect(document.querySelector('[data-timeline] [data-gap]')).toBeNull();
    });

    it('explains the unread entries when they are selected, and counts an entry from the journal’s start', () => {
        const { unmount } = render(<RunsShow {...props(cutRun(), { selected: 'run:unread' })} />);

        expect(document.querySelector('[data-inspector="unread"]')?.textContent).toContain('nothing on this page is worked out from them');
        unmount();

        render(<RunsShow {...props(cutRun(), { selected: 'step:send welcome email' })} />);
        expect(document.querySelector('[data-inspector="entry"]')?.textContent).toContain('#9 of 9');
    });

    it('doesn’t say the run has no such entry', () => {
        render(<RunsShow {...props(cutRun(), { unknownEntry: 'step:validate customer' })} />);

        expect(document.querySelector('[data-unknown-entry]')?.textContent).toContain('may be one of the earlier entries Spinto didn’t read');
    });

    it('replays from the first entry it read, with the unread ones still drawn', () => {
        const detail = cutRun();
        const { start } = replaySpan(detail);

        expect(start).toBe(Date.parse(detail.entries[0]!.startedAt));
        expect(runAt(detail, start).graph.nodes.map((each) => each.id)).toEqual(['run:start', 'run:unread', detail.entries[0]!.id, 'run:frontier']);
    });
});

describe('a run that should be moving', () => {
    const stalled = (activity: 'overdue' | 'awaitingWorker' | 'leaseLapsed') => {
        const detail = activity === 'leaseLapsed' ? retryingRun() : waitingRun();

        detail.run.status = activity === 'leaseLapsed' ? 'running' : 'waiting';
        detail.run.activity = activity;
        detail.run.wakeAt = activity === 'overdue' ? { state: 'value', value: '2026-12-02T04:00:00Z' } : { state: 'none' };

        return detail;
    };

    it.each([
        ['overdue', 'Overdue', 'Overdue: no worker has woken this run'],
        ['awaitingWorker', 'Resumed, waiting for a worker', 'Resumed, waiting for a worker'],
        ['leaseLapsed', 'Lease lapsed', 'Lease lapsed: the worker may have stopped'],
    ] as const)('reads %s in the header, says why, and gives workflow:recover', (activity, badge, heading) => {
        render(<RunsShow {...props(stalled(activity))} />);

        const header = document.querySelector('header')!;

        expect(within(header).getAllByText(badge)[0]).toBeTruthy();
        expect(header.querySelector(`[data-activity="${activity}"]`)?.textContent).toContain(heading);
        expect(header.querySelector('[data-command="workflow:recover"]')).toBeTruthy();
    });

    it('explains nothing for a run that is simply waiting', () => {
        render(<RunsShow {...props(waitingRun())} />);

        expect(document.querySelector('[data-activity]')).toBeNull();
    });
});

import { expect, test, type Browser } from '@playwright/test';
import { capture, open, themes, widths } from './check';

// Every page of a running host application, read from its real workflow store and queue tables.
const pages = [
    ['overview', '/spinto'],
    ['runs', '/spinto/runs'],
    ['failures', '/spinto/failures'],
    ['waiting', '/spinto/waiting'],
    ['workflows', '/spinto/workflows'],
    ['queues', '/spinto/queues'],
    ['failed-jobs', '/spinto/failed-jobs'],
    ['batches', '/spinto/batches'],
    ['workers', '/spinto/workers'],
    ['traces', '/spinto/traces'],
    ['verification', '/spinto/verification'],
    ['environment', '/spinto/environment'],
] as const;

// Records whose IDs the application chose: each is the one at that place in the list that links to it, newest first.
const records = [
    ['run', '/spinto/runs?status=completed&workflow=customers.onboard', '/spinto/runs/', 0],
    ['failed-job', '/spinto/failed-jobs', '/spinto/failed-jobs/', 0],
    ['batch', '/spinto/batches', '/spinto/batches/', 0],
    ['job', '/spinto/traces', '/spinto/jobs/', 0],
    // The waiting list puts the runs that need a worker first.
    ['overdue-run', '/spinto/waiting', '/spinto/runs/', 0],
    ['awaiting-worker-run', '/spinto/waiting', '/spinto/runs/', 1],
    ['lease-lapsed-run', '/spinto/runs?status=running', '/spinto/runs/', 0],
] as const;

test.skip(!process.env.SPINTO_APP_URL, 'Set SPINTO_APP_URL to a running host application, such as http://127.0.0.1:8102.');

/** The `nth` record `list` links to whose path starts with `prefix`, or `null` when the list has none. */
async function newest(browser: Browser, baseURL: string, list: string, prefix: string, nth: number): Promise<string | null> {
    const page = await browser.newPage({ baseURL });

    try {
        await page.goto(list);
        await page.locator('#content').waitFor();
        await page.waitForLoadState('networkidle');

        const links = await page.locator(`#content a[href^="${prefix}"]`).evaluateAll((anchors) => anchors.map((anchor) => anchor.getAttribute('href')));

        return [...new Set(links)][nth] ?? null;
    } catch {
        return null;
    } finally {
        await page.close();
    }
}

for (const [name, path] of pages) {
    for (const width of widths) {
        for (const theme of themes) {
            test(`${name} at ${width}px, ${theme}`, async ({ page }, testInfo) => {
                await open(page, path, width, theme);
                await capture(page, `app-${name}-${width}-${theme}`, testInfo);
            });
        }
    }
}

for (const [name, list, prefix, nth] of records) {
    for (const width of widths) {
        for (const theme of themes) {
            test(`${name} at ${width}px, ${theme}`, async ({ page, browser, baseURL }, testInfo) => {
                const path = await newest(browser, baseURL!, list, prefix, nth);

                test.skip(path === null, `${list} links to no ${name}.`);
                await open(page, path!, width, theme);
                await capture(page, `app-${name}-${width}-${theme}`, testInfo);
            });
        }
    }
}

// A completed run replayed on its own page (SPEC R90): part-way through, with the entry it last reached selected in the
// graph, the timeline and the inspector, and keyboard focus on the replay's controls.
for (const width of widths) {
    for (const theme of themes) {
        test(`run replay at ${width}px, ${theme}`, async ({ page, browser, baseURL }, testInfo) => {
            const path = await newest(browser, baseURL!, '/spinto/runs?status=completed&workflow=customers.onboard', '/spinto/runs/', 0);

            test.skip(path === null, 'No completed run of customers.onboard to replay.');
            await open(page, path!, width, theme);

            const graph = page.locator('[data-graph]');
            const everyEntry = await graph.locator('[data-node^="step:"], [data-node^="wait:"], [data-node^="sleep:"]').count();

            await page.getByRole('button', { name: 'Replay' }).click();

            const slider = page.getByRole('slider', { name: 'Recorded moment' });

            await slider.fill(String(Math.floor(Number(await slider.getAttribute('max')) / 2)));
            await expect(graph.locator('[data-node="run:frontier"]')).toBeVisible();
            await expect(graph.locator('[data-node="run:end"]')).toHaveCount(0);

            const reached = graph.locator('[data-node^="step:"], [data-node^="wait:"], [data-node^="sleep:"]');

            expect(await reached.count()).toBeGreaterThan(0);
            expect(await reached.count()).toBeLessThan(everyEntry);

            const entry = (await reached.last().getAttribute('data-node'))!;

            await reached.last().click();
            await expect(graph.locator(`[data-node="${entry}"]`)).toHaveAttribute('aria-pressed', 'true');
            await expect(page.locator(`[data-timeline] [data-entry="${entry}"]`)).toHaveAttribute('data-selected', 'true');
            // Below 1024px the inspector opens as a sheet over the page.
            const inspector = width < 1024 ? page.getByRole('dialog') : page.locator('[data-inspector="entry"]');

            await expect(inspector.locator('h2').first()).toHaveText(entry.slice(entry.indexOf(':') + 1));

            if (width < 1024) await page.keyboard.press('Escape');

            const next = page.getByRole('button', { name: 'Next recorded moment' });

            await next.focus();
            await page.keyboard.press('Enter');
            await expect(next).toBeFocused();
            expect(await next.evaluate((button) => getComputedStyle(button).outlineStyle !== 'none' || getComputedStyle(button).boxShadow !== 'none')).toBe(true);
            await page.getByRole('group', { name: 'Replay controls' }).scrollIntoViewIfNeeded();
            await capture(page, `app-run-replay-${width}-${theme}`, testInfo);
        });
    }
}

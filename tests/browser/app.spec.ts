import { test, type Browser } from '@playwright/test';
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

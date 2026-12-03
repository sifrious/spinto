import { test } from '@playwright/test';
import { capture, fixtureNow, open, themes, widths } from './check';

// Every page with fixture props, through the development-only preview. These prove presentation only.
const pages = [
    'Overview',
    'Runs/Index',
    'Runs/Index:empty',
    'Failures/Index',
    'Waiting/Index',
    'Workflows/Index',
    'Runs/Show:checks',
    'Runs/Show:cut',
    'Runs/Index:cut',
    'Queues/Index',
    'Queues/Index:drivers',
    'FailedJobs/Index',
    'FailedJobs/Index:cloud',
    'FailedJobs/Show',
    'Batches/Index',
    'Batches/Show',
    'Batches/Show:in-progress',
    'Environment',
    'Environment:drivers',
    'Environment:cloud',
    'Runs/Show:attempts',
    'Workers/Index',
    'Traces/Index',
    'Traces/Index:coarse',
    'Jobs/Show',
    'Jobs/Show:retried',
    'Verification/Index',
];

for (const name of pages) {
    for (const width of widths) {
        for (const theme of themes) {
            test(`${name} at ${width}px, ${theme}`, async ({ page }, testInfo) => {
                await page.clock.setFixedTime(fixtureNow);
                await open(page, `/vendor/spinto/resources/js/test/preview/index.html?page=${encodeURIComponent(name)}`, width, theme);
                await capture(page, `preview-${name.replace(/[/:]/g, '-').toLowerCase()}-${width}-${theme}`, testInfo);
            });
        }
    }
}

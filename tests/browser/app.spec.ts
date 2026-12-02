import { test } from '@playwright/test';
import { capture, open, themes, widths } from './check';

// Every page of a running host application, read from its real workflow store.
const pages = [
    ['overview', '/spinto'],
    ['runs', '/spinto/runs'],
    ['failures', '/spinto/failures'],
    ['waiting', '/spinto/waiting'],
    ['workflows', '/spinto/workflows'],
] as const;

test.skip(!process.env.SPINTO_APP_URL, 'Set SPINTO_APP_URL to a running host application, such as http://127.0.0.1:8102.');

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

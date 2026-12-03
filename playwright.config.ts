import { defineConfig } from '@playwright/test';

/*
 * Browser checks: screenshots at three widths in both themes, and axe's WCAG 2.2 A and AA rules. Development only;
 * nothing in CI runs them.
 *
 *     npx playwright test
 *
 * The `preview` project renders every page with fixture props through Vite's dev server, which Playwright starts.
 * The `app` project opens a running host application, such as the onboarding example, at SPINTO_APP_URL, and is
 * skipped without it. Screenshots go to SPINTO_EVIDENCE, or test-results/screens. Set SPINTO_PREVIEW_PORT to run two
 * checkouts at once: Playwright reuses whatever already answers on the port.
 */
const previewPort = process.env.SPINTO_PREVIEW_PORT ?? '5199';

export default defineConfig({
    testDir: 'tests/browser',
    fullyParallel: true,
    // A committed `.only` leaves out every other test, and the run still passes.
    forbidOnly: true,
    reporter: 'list',
    // Vite's dev server may reload the preview once while it first compiles the stylesheet.
    retries: 1,
    use: { trace: 'off' },
    projects: [
        { name: 'preview', use: { baseURL: `http://127.0.0.1:${previewPort}` }, testMatch: 'preview.spec.ts' },
        { name: 'app', use: { baseURL: process.env.SPINTO_APP_URL ?? 'http://127.0.0.1:8102' }, testMatch: 'app.spec.ts' },
        { name: 'exports', use: { baseURL: process.env.SPINTO_APP_URL ?? 'http://127.0.0.1:8102', acceptDownloads: true }, testMatch: 'exports.spec.ts' },
    ],
    webServer: {
        command: `npx vite --port ${previewPort} --strictPort --host 127.0.0.1`,
        url: `http://127.0.0.1:${previewPort}/vendor/spinto/resources/js/test/preview/index.html`,
        reuseExistingServer: true,
    },
});

import { defineConfig } from '@playwright/test';

/*
 * Browser checks: screenshots at three widths in both themes, and axe's WCAG 2.2 A and AA rules. Development only;
 * nothing in CI runs them.
 *
 *     npx playwright test
 *
 * The `preview` project renders every page with fixture props through Vite's dev server, which Playwright starts.
 * The `app` project opens a running host application, such as the onboarding example, at SPINTO_APP_URL, and is
 * skipped without it. Screenshots go to SPINTO_EVIDENCE, or test-results/screens.
 */
export default defineConfig({
    testDir: 'tests/browser',
    fullyParallel: true,
    reporter: 'list',
    // Vite's dev server may reload the preview once while it first compiles the stylesheet.
    retries: 1,
    use: { trace: 'off' },
    projects: [
        { name: 'preview', use: { baseURL: 'http://127.0.0.1:5199' }, testMatch: 'preview.spec.ts' },
        { name: 'app', use: { baseURL: process.env.SPINTO_APP_URL ?? 'http://127.0.0.1:8102' }, testMatch: 'app.spec.ts' },
        { name: 'exports', use: { baseURL: process.env.SPINTO_APP_URL ?? 'http://127.0.0.1:8102', acceptDownloads: true }, testMatch: 'exports.spec.ts' },
    ],
    webServer: {
        command: 'npx vite --port 5199 --strictPort --host 127.0.0.1',
        url: 'http://127.0.0.1:5199/vendor/spinto/resources/js/test/preview/index.html',
        reuseExistingServer: true,
    },
});

import AxeBuilder from '@axe-core/playwright';
import { expect, test, type Page } from '@playwright/test';
import { mkdirSync, readFileSync, writeFileSync } from 'node:fs';
import { join, resolve } from 'node:path';
import { darkMargins } from './pdfMargins';

/*
 * The printable reports against a running host application with real data, such as the onboarding example after
 * scripts/demo/launch.sh (SPEC R80–R83). Each report is printed to a Letter PDF, its graph and timeline images are
 * saved, and axe checks the page. Nothing may be cut short with "…", and the console may show no content security
 * policy violation. Skipped without SPINTO_APP_URL.
 *
 *     SPINTO_APP_URL=http://127.0.0.1:8110 SPINTO_EVIDENCE=… npx playwright test --project exports
 */

const evidence = resolve(process.env.SPINTO_EVIDENCE ?? 'test-results/exports');

test.skip(!process.env.SPINTO_APP_URL, 'needs a running host application at SPINTO_APP_URL');

let violations: string[] = [];

test.beforeEach(({ context }) => {
    violations = [];
    context.on('console', (message) => {
        const text = message.text();

        if (/Content Security Policy/i.test(text)) violations.push(`${message.location().url}: ${text}`);
    });
});

test.afterEach(() => {
    expect(violations, 'content security policy violations in the console').toEqual([]);
});

/**
 * What a printed report cuts short: text ending in "…", and text clipped by its box. Paper has no hover to show the
 * rest. Screen-reader-only text is meant to be invisible and isn't counted; the report's SVG images are checked too.
 */
async function cutOff(page: Page): Promise<string[]> {
    return page.locator('[data-report]').evaluate((report) => {
        const found: string[] = [];
        const shown = (element: Element) => element.getClientRects().length > 0 && !element.closest('.sr-only');
        const walker = document.createTreeWalker(report, NodeFilter.SHOW_TEXT);

        while (walker.nextNode()) {
            const parent = walker.currentNode.parentElement!;

            if (walker.currentNode.textContent!.includes('…') && shown(parent)) found.push(`"…" in ${walker.currentNode.textContent}`);
        }

        for (const element of report.querySelectorAll('*')) {
            const style = getComputedStyle(element);
            const clips = style.textOverflow === 'ellipsis' || style.overflowX === 'hidden';

            if (clips && shown(element) && element.scrollWidth > element.clientWidth + 1 && element.textContent!.trim()) found.push(`clipped: ${element.textContent!.trim()}`);
        }

        for (const image of report.querySelectorAll<HTMLImageElement>('img[src^="data:image/svg+xml"]')) {
            if (decodeURIComponent(image.src).includes('…')) found.push(`"…" in the image ${image.alt}`);
        }

        return found;
    });
}

/** A run of the demo in this status, from the runs list. */
async function runId(page: Page, status: string): Promise<string> {
    const response = await page.request.get(`/spinto/reports/runs?format=json&sections=runs&status=${status}&rows=25`);
    expect(response.ok()).toBe(true);
    const report = await response.json();
    const run = report.records.runs.items[0];
    expect(run, `a ${status} run`).toBeTruthy();

    return run.id;
}

/** Opens a report as print would lay it out, saves it as a Letter PDF, and checks it with axe. */
async function print(page: Page, url: string, name: string) {
    mkdirSync(evidence, { recursive: true });
    await page.setViewportSize({ width: 1280, height: 900 });
    await page.emulateMedia({ colorScheme: 'dark', reducedMotion: 'reduce' });
    await page.goto(url);
    await page.locator('[data-report]').waitFor();
    await page.waitForLoadState('networkidle');

    // Always light, whatever the viewer chose; no dashboard shell.
    await expect(page.locator('html')).not.toHaveClass(/dark/);
    await expect(page.getByRole('navigation', { name: 'Spinto' })).toHaveCount(0);
    await expect(page.getByRole('button', { name: 'Save as PDF' })).toBeVisible();

    await page.screenshot({ path: join(evidence, `${name}.screen.png`), fullPage: true });

    const results = await new AxeBuilder({ page }).withTags(['wcag2a', 'wcag2aa', 'wcag21a', 'wcag21aa', 'wcag22aa', 'best-practice']).analyze();
    const violations = results.violations.map((violation) => ({
        id: violation.id,
        impact: violation.impact,
        help: violation.help,
        nodes: violation.nodes.map((node) => node.target),
    }));
    writeFileSync(join(evidence, `${name}.axe.json`), JSON.stringify({ url: page.url(), passes: results.passes.length, violations }, null, 2));
    expect(violations, `axe violations on ${name}`).toEqual([]);

    await page.emulateMedia({ media: 'print', colorScheme: 'light' });
    await expect(page.locator('[data-report-toolbar]')).toBeHidden();
    expect(await cutOff(page), `text cut short on ${name}`).toEqual([]);

    // Nothing is wider than the sheet's content (Letter less its margins), or Chromium would shrink the whole page.
    const sheet = (await page.locator('[data-report]').getAttribute('data-report-page')) === 'landscape' ? 941 : 701;
    await page.setViewportSize({ width: sheet, height: 900 });
    expect(await page.evaluate(() => document.documentElement.scrollWidth), `${name} fits its sheet`).toBeLessThanOrEqual(sheet);
    const light = await page.pdf({ path: join(evidence, `${name}.pdf`), format: 'Letter', preferCSSPageSize: true, printBackground: true });
    expect(darkMargins(light), `${name}.pdf margins`).toEqual([]);

    // Printed from a dark system theme, every sheet is still white to its edges, footer included.
    await page.emulateMedia({ media: 'print', colorScheme: 'dark' });
    const dark = await page.pdf({ path: join(evidence, `${name}.dark.pdf`), format: 'Letter', preferCSSPageSize: true, printBackground: true });
    expect(darkMargins(dark), `${name}.dark.pdf margins`).toEqual([]);
    await page.emulateMedia({ media: 'screen' });
}

/** Saves an image from the visualization menu, both formats; `suffix` picks the menu's other direction, such as top to bottom. */
async function images(page: Page, what: string, label: string, name: string, suffix = '') {
    for (const [item, extension] of [
        [`Download SVG${suffix}`, 'svg'],
        [`Download PNG (2×)${suffix}`, 'png'],
    ] as const) {
        await page.getByRole('button', { name: `Save the ${label} as an image` }).click();
        const download = page.waitForEvent('download');
        await page.getByRole('menuitem', { name: item, exact: true }).click();
        const file = await download;
        expect(file.suggestedFilename()).toMatch(new RegExp(`^spinto-${what}-[0-9a-f]{8}-\\d{8}-\\d{6}\\.${extension}$`));
        await file.saveAs(join(evidence, `${name}.${extension}`));
    }

    expect(readFileSync(join(evidence, `${name}.svg`), 'utf8'), `${name}.svg cuts nothing short`).not.toContain('…');

    // The SVG file follows the reader's dark setting: show the saved file to a dark reader to see that it does.
    const viewer = await page.context().newPage();
    await viewer.emulateMedia({ colorScheme: 'dark' });
    const file = readFileSync(join(evidence, `${name}.svg`)).toString('base64');
    await viewer.setContent(`<body style="margin:0;background:#09090b"><img alt="" src="data:image/svg+xml;base64,${file}"></body>`);
    await viewer.locator('img').screenshot({ path: join(evidence, `${name}.dark.png`) });
    await viewer.close();
}

test('a failed run', async ({ page }) => {
    const id = await runId(page, 'failed');
    await print(page, `/spinto/reports/run/${id}`, 'run-failed');
    await expect(page.locator('[data-report-section="timeline"] img').first()).toBeVisible();
});

test('a completed run, with payloads, and its images', async ({ page }) => {
    const id = await runId(page, 'completed');
    await print(page, `/spinto/reports/run/${id}?sections=graph,timeline,entries,attempts,waits,checks,payloads`, 'run-completed');
    await expect(page.locator('[data-report-section="payloads"]')).toBeVisible();

    await page.goto(`/spinto/runs/${id}`);
    await images(page, 'graph', 'execution graph', 'graph');
    await images(page, 'graph-down', 'execution graph', 'graph-down', ', top to bottom');
    await images(page, 'timeline', 'timeline', 'timeline');
});

test('the interrupted run’s attempt tree, printed and as images', async ({ page }) => {
    const id = process.env.SPINTO_ATTEMPTS_RUN ?? (await runId(page, 'completed'));
    await print(page, `/spinto/reports/run/${id}?sections=attempts`, 'run-attempts');
    await expect(page.locator('[data-report-section="attempts"] img').first()).toBeVisible();

    await page.goto(`/spinto/runs/${id}`);
    await images(page, 'attempts', 'attempt tree', 'attempts');
});

test('a waiting run', async ({ page }) => {
    const id = await runId(page, 'waiting');
    await print(page, `/spinto/reports/run/${id}`, 'run-waiting');
});

test('the runs, failures and waiting lists', async ({ page }) => {
    await print(page, '/spinto/reports/runs?rows=100', 'runs');
    await print(page, '/spinto/reports/failures', 'failures');
    await print(page, '/spinto/reports/waiting', 'waiting');
});

test('the queues, with failed job payloads', async ({ page }) => {
    await print(page, '/spinto/reports/queues?sections=queues,failedJobs,batches,payloads', 'queues');
});

test('the environment, with the dashboard set to dark', async ({ page, context }) => {
    // The appearance setting, not only the system theme: the report is light all the same.
    await context.addInitScript(() => localStorage.setItem('spinto.appearance', 'dark'));
    await print(page, '/spinto/reports/environment', 'environment');
});

test('an export of a filtered list holds the rows the page shows', async ({ page }) => {
    for (const [kind, path] of [
        ['runs', 'runs'],
        ['failures', 'failures'],
        ['waiting', 'waiting'],
    ] as const) {
        // An attribute filter, which the page applies from its address without a control of its own.
        const listed = await (await page.request.get(`/spinto/reports/${kind}?format=json&sections=runs&rows=25`)).json();
        const customer = listed.records.runs.items[0].attributes.customer;
        expect(customer, `a ${kind} run with a customer attribute`).toBeTruthy();

        await page.goto(`/spinto/${path}?attribute=${encodeURIComponent(`customer=${customer}`)}`);
        const shown = await page.locator('table [data-identifier]').evaluateAll((cells) => cells.map((cell) => cell.getAttribute('data-identifier')));
        expect(shown.length, `${kind} filtered by customer=${customer}`).toBeGreaterThan(0);

        await page.getByRole('button', { name: 'Export' }).click();
        const dialog = page.locator(`[data-export-form="${kind}"]`);
        await expect(dialog.getByRole('textbox', { name: 'Attribute' })).toHaveValue(`customer=${customer}`);
        await dialog.getByRole('radio', { name: /JSON/ }).click();
        const download = page.waitForEvent('download');
        await dialog.getByRole('button', { name: 'Download JSON' }).click();
        const report = JSON.parse(readFileSync(await (await download).path(), 'utf8'));

        expect(report.records.runs.items.map((run: { id: string }) => run.id)).toEqual(shown);
        expect(report.filters.find((filter: { key: string }) => filter.key === 'attribute')?.value).toBe(`customer=${customer}`);
    }
});

test('the Export dialog opens the printable report from the page’s filters', async ({ page, context }) => {
    await page.goto('/spinto/failures?workflow=customers.onboard');
    await page.getByRole('button', { name: 'Export' }).click();
    const dialog = page.getByRole('form', { name: 'Export failed runs' });
    await expect(dialog).toBeVisible();
    const opened = context.waitForEvent('page');
    await dialog.getByRole('button', { name: 'Open printable report' }).click();
    const report = await opened;
    await report.waitForLoadState();
    expect(new URL(report.url()).search).toBe('?sections=summary%2Cruns&workflow=customers.onboard&rows=100');
    await report.close();

    await page.getByRole('button', { name: 'Export' }).click();
    await dialog.getByRole('radio', { name: /JSON/ }).click();
    const download = page.waitForEvent('download');
    await dialog.getByRole('button', { name: 'Download JSON' }).click();
    const file = await download;
    expect(file.suggestedFilename()).toMatch(/^spinto-failures-\d{8}-\d{6}\.json$/);
    await file.saveAs(join(evidence, 'failures.json'));
});

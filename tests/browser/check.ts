import AxeBuilder from '@axe-core/playwright';
import { expect, type Page, type TestInfo } from '@playwright/test';
import { mkdirSync, writeFileSync } from 'node:fs';
import { join } from 'node:path';

export const widths = [390, 768, 1280] as const;
export const themes = ['light', 'dark'] as const;

const evidence = process.env.SPINTO_EVIDENCE ?? 'test-results/screens';

/** Fixtures are written relative to this moment. */
export const fixtureNow = new Date('2026-12-01T12:00:00Z');

/** What each page's browser reported breaking its Content Security Policy, from the moment `open` loads it. */
const policyViolations = new WeakMap<Page, string[]>();

/** Every other error each page's console reported, and every uncaught exception, from the moment `open` loads it. */
const consoleErrors = new WeakMap<Page, string[]>();

/** Opens `url` at `width` in `theme`, the way a person with that appearance setting would. */
export async function open(page: Page, url: string, width: number, theme: (typeof themes)[number]) {
    const reported: string[] = [];
    const errors: string[] = [];
    policyViolations.set(page, reported);
    consoleErrors.set(page, errors);
    page.on('console', (message) => {
        if (message.text().includes('Content Security Policy')) reported.push(message.text());
        else if (message.type() === 'error') errors.push(message.text());
    });
    page.on('pageerror', (error) => errors.push(error.message));

    await page.setViewportSize({ width, height: 900 });
    await page.emulateMedia({ colorScheme: theme, reducedMotion: 'reduce' });
    await page.goto(url);
    await page.locator('#content').waitFor();
    await expect(page.locator('html')).toHaveClass(theme === 'dark' ? /dark/ : /^(?!.*dark)/);
}

/**
 * A full-page screenshot, and axe's WCAG 2.2 A and AA results, saved as evidence. Fails on any violation, on anything
 * the page's Content Security Policy blocked, and on any other console error.
 */
export async function capture(page: Page, name: string, testInfo: TestInfo) {
    mkdirSync(evidence, { recursive: true });

    // Let deferred props, fonts and the changed-row flash settle.
    await page.waitForLoadState('networkidle');

    expect(policyViolations.get(page) ?? [], `${name} breaks its Content Security Policy`).toEqual([]);
    expect(consoleErrors.get(page) ?? [], `${name} reports console errors`).toEqual([]);

    // Wide tables scroll inside their box; the page itself never scrolls sideways.
    const overflow = await page.evaluate(() => document.documentElement.scrollWidth - window.innerWidth);
    expect(overflow, `${name} scrolls sideways`).toBeLessThanOrEqual(0);

    await page.screenshot({ path: join(evidence, `${name}.png`), fullPage: true });

    const results = await new AxeBuilder({ page }).withTags(['wcag2a', 'wcag2aa', 'wcag21a', 'wcag21aa', 'wcag22aa', 'best-practice']).analyze();
    const violations = results.violations.map((violation) => ({
        id: violation.id,
        impact: violation.impact,
        help: violation.help,
        nodes: violation.nodes.map((node) => ({ target: node.target, summary: node.failureSummary })),
    }));

    writeFileSync(join(evidence, `${name}.axe.json`), JSON.stringify({ url: page.url(), passes: results.passes.length, violations }, null, 2));
    await testInfo.attach(`${name}.axe.json`, { body: JSON.stringify(violations, null, 2), contentType: 'application/json' });

    expect(violations, `axe violations on ${name}`).toEqual([]);
}

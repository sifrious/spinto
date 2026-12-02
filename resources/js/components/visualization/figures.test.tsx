import { existsSync, mkdirSync, readFileSync, writeFileSync } from 'node:fs';
import { resolve } from 'node:path';
import type { ReactElement } from 'react';
import { renderToStaticMarkup } from 'react-dom/server';
import { describe, expect, it } from 'vitest';
import { standaloneSvg, svgOf } from './export';
import { ClusterField } from './fields/ClusterField';
import { LayerField } from './fields/LayerField';
import { NetworkField } from './fields/NetworkField';
import { TimelineField } from './fields/TimelineField';
import { attempts, type Figure, mcp, onboardingGraph, onboardingTimeline, reader, recovery, statusIllustration, tries } from './figures';

const out = resolve(__dirname, '../../../../docs/images/visualizations');
// Vitest leaves stylesheets out of the module graph, `?raw` included, so the test reads the file the bundle embeds.
const css = readFileSync(resolve(__dirname, 'fields/fields.css'), 'utf8');
const write = process.env.SPINTO_WRITE_FIGURES === '1';

function file(figure: Figure<unknown>, element: ReactElement, view: string): string {
    return standaloneSvg(svgOf(renderToStaticMarkup(element)), { title: figure.title, description: figure.description, source: figure.source, readAt: figure.readAt, view }, { css });
}

const figures: [Figure<unknown>, () => ReactElement, string][] = [
    [reader, () => <NetworkField input={reader.input} title={reader.title} description={reader.description} />, 'figure.network@1'],
    [mcp, () => <LayerField input={mcp.input} title={mcp.title} description={mcp.description} />, 'figure.layers@1'],
    [recovery, () => <TimelineField input={recovery.input} title={recovery.title} description={recovery.description} />, 'figure.timeline@1'],
    [onboardingGraph, () => <NetworkField input={onboardingGraph.input} title={onboardingGraph.title} description={onboardingGraph.description} />, 'run.graph@1'],
    [onboardingTimeline, () => <TimelineField input={onboardingTimeline.input} title={onboardingTimeline.title} description={onboardingTimeline.description} />, 'run.timeline@1'],
    [attempts, () => <NetworkField input={attempts.input} title={attempts.title} description={attempts.description} />, 'run.attempts@1'],
    [tries, () => <TimelineField input={tries.input} title={tries.title} description={tries.description} />, 'run.tries@1'],
    [statusIllustration, () => <ClusterField input={statusIllustration.input} title={statusIllustration.title} description={statusIllustration.description} />, 'runs.byStatus@1'],
];

describe('figures', () => {
    for (const [figure, element, view] of figures) {
        it(`${figure.name} renders the same bytes every time and matches docs/images/visualizations/${figure.name}.svg`, () => {
            const svg = file(figure, element(), view);

            expect(file(figure, element(), view)).toBe(svg);
            expect(svg).toContain(`<title id="viz-title">${figure.title}</title>`);

            const path = resolve(out, `${figure.name}.svg`);

            if (write) {
                mkdirSync(out, { recursive: true });
                writeFileSync(path, svg);
            }

            expect(existsSync(path), `${path} is missing; run SPINTO_WRITE_FIGURES=1 npx vitest run resources/js/components/visualization/figures.test.tsx`).toBe(true);
            expect(readFileSync(path, 'utf8')).toBe(svg);
        });
    }
});

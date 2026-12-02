import { escapeXml, zinc } from './svg';

/*
 * A drawing as a file: one standalone SVG with its title, description and provenance inside, so the image explains
 * itself wherever it ends up. The builders in this folder draw `<svg>` markup with presentation attributes in the
 * light theme's colours; the stylesheet passed here decides the rest: by default the image follows the reader's
 * light or dark setting, and a printed report passes `LIGHT_CSS` to stay light.
 */

export interface ExportMeta {
    title: string;
    description: string;
    /** Where the records came from: a run ID, a filter, or "illustration". */
    source: string;
    /** When the records were read, as ISO 8601, or null for an illustration. */
    readAt: string | null;
    /** The id and version of the view that drew it, such as `spinto.graph@1`. */
    view: string;
}

/** The space around a drawing in its file. */
export const STANDALONE_PADDING = 16;

/** Light only, for paper and for a PNG, which can't follow the reader's setting. */
export const LIGHT_CSS = ':root { color-scheme: light; }';

/**
 * Each light colour the builders draw with, and its dark-theme counterpart from the dashboard's dark palette. A
 * presentation attribute loses to any stylesheet rule, so these override the drawing without touching it.
 */
const dark: Array<[attribute: 'fill' | 'stroke', light: string, dark: string]> = [
    ['fill', '#ffffff', '#27272a'],
    ['stroke', '#ffffff', '#18181b'],
    ['fill', zinc[50], '#1f1f23'],
    ['fill', zinc[200], zinc[700]],
    ['stroke', zinc[200], zinc[700]],
    ['stroke', zinc[100], '#27272a'],
    ['fill', zinc[300], zinc[600]],
    ['stroke', zinc[300], zinc[600]],
    ['fill', zinc[400], zinc[500]],
    ['stroke', zinc[400], zinc[500]],
    ['fill', zinc[500], zinc[400]],
    ['fill', zinc[600], zinc[300]],
    ['fill', zinc[900], zinc[50]],
    ['fill', '#0369a1', '#38bdf8'],
    ['fill', '#15803d', '#4ade80'],
    ['fill', '#92400e', '#fbbf24'],
    ['fill', '#b91c1c', '#f87171'],
    ['fill', '#fef3c7', '#422006'],
];

/** The stylesheet of a standalone image: light, and dark when the reader's system asks for it. */
export function standaloneCss(): string {
    const rules = dark.map(([attribute, light, night]) => `[${attribute}="${light}"] { ${attribute}: ${night}; }`).join(' ');

    return `:root { color-scheme: light dark; } @media (prefers-color-scheme: dark) { ${rules} [data-page] { fill: ${zinc[900]}; } }`;
}

/**
 * Wraps one drawing's `<svg>` markup as a file. Interactive attributes are removed, the size is kept with `padding`
 * around it, and the title, description and provenance go inside.
 */
export function standaloneSvg(svgMarkup: string, meta: ExportMeta, { padding = STANDALONE_PADDING, css = standaloneCss() }: { padding?: number; css?: string } = {}): string {
    const open = svgMarkup.match(/^<svg\b[^>]*>/);

    if (!open) throw new Error('standaloneSvg needs markup that starts with <svg>.');

    const width = Number(open[0].match(/\bwidth="([\d.]+)"/)?.[1] ?? 0);
    const height = Number(open[0].match(/\bheight="([\d.]+)"/)?.[1] ?? 0);
    const body = svgMarkup.slice(open[0].length, svgMarkup.lastIndexOf('</svg>')).replace(/\s(?:role="button"|tabindex="0"|tabIndex="0"|aria-pressed="(?:true|false)")/g, '');
    const provenance = JSON.stringify({ view: meta.view, source: meta.source, readAt: meta.readAt });
    const outerWidth = width + 2 * padding;
    const outerHeight = height + 2 * padding;

    return [
        `<svg xmlns="http://www.w3.org/2000/svg" width="${outerWidth}" height="${outerHeight}" viewBox="0 0 ${outerWidth} ${outerHeight}" role="img" aria-labelledby="spinto-title spinto-desc">`,
        `<title id="spinto-title">${escapeXml(meta.title)}</title>`,
        `<desc id="spinto-desc">${escapeXml(meta.description)}</desc>`,
        `<metadata>${escapeXml(provenance)}</metadata>`,
        `<style>${css}</style>`,
        `<rect data-page="" width="${outerWidth}" height="${outerHeight}" fill="#ffffff"/>`,
        `<g transform="translate(${padding} ${padding})">${body}</g>`,
        '</svg>',
        '',
    ].join('\n');
}

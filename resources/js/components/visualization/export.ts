import fieldsCss from './fields/fields.css?raw';

/**
 * A field as a file: one standalone SVG that looks like the page it came from, in light or dark to match the reader's
 * system, with the facts needed to reproduce it written inside. Works on any rendered field: pass the `<svg>` the page
 * drew, or the markup a server render produced.
 */
export interface ExportMeta {
    title: string;
    description: string;
    /** Where the records came from: a run id, a filter, or "illustration". */
    source: string;
    /** When the records were read, as ISO 8601, or null for an illustration. */
    readAt: string | null;
    /** The registry id and version of the view. */
    view: string;
}

const escape = (text: string) => text.replace(/&/g, '&amp;').replace(/</g, '&lt;').replace(/>/g, '&gt;').replace(/"/g, '&quot;');

/** The field stylesheet, with the dark palette applied by the reader's system setting instead of a page class. */
export function standaloneCss(css: string = fieldsCss): string {
    const dark = css.match(/:where\(\.dark\) \.viz,\s*\.viz\.viz-dark \{([^}]*)\}/);

    return `${css}\n@media (prefers-color-scheme: dark) { .viz {${dark?.[1] ?? ''}} }\nsvg.viz { background: var(--viz-panel); font-family: ui-sans-serif, system-ui, -apple-system, 'Segoe UI', sans-serif; }`;
}

/**
 * Wraps one field's `<svg>` markup as a file. Interactive attributes are removed, the size is kept, and the title,
 * description and provenance go inside, so the image explains itself wherever it ends up.
 */
export function standaloneSvg(svgMarkup: string, meta: ExportMeta, { padding = 16, css }: { padding?: number; css?: string } = {}): string {
    const open = svgMarkup.match(/^<svg\b[^>]*>/);

    if (!open) throw new Error('standaloneSvg needs markup that starts with <svg>.');

    const width = Number(open[0].match(/\bwidth="([\d.]+)"/)?.[1] ?? 0);
    const height = Number(open[0].match(/\bheight="([\d.]+)"/)?.[1] ?? 0);
    const body = svgMarkup
        .slice(open[0].length, svgMarkup.lastIndexOf('</svg>'))
        .replace(/\s(?:role="button"|tabindex="0"|tabIndex="0"|aria-pressed="(?:true|false)")/g, '');
    const provenance = JSON.stringify({ view: meta.view, source: meta.source, readAt: meta.readAt });
    const outerWidth = width + 2 * padding;
    const outerHeight = height + 2 * padding;

    return [
        `<svg xmlns="http://www.w3.org/2000/svg" class="viz" width="${outerWidth}" height="${outerHeight}" viewBox="0 0 ${outerWidth} ${outerHeight}" role="img" aria-labelledby="viz-title viz-desc">`,
        `<title id="viz-title">${escape(meta.title)}</title>`,
        `<desc id="viz-desc">${escape(meta.description)}</desc>`,
        `<metadata>${escape(provenance)}</metadata>`,
        `<style>${standaloneCss(css)}</style>`,
        `<g transform="translate(${padding} ${padding})">${body}</g>`,
        '</svg>',
        '',
    ].join('\n');
}

/** Pulls a field's drawing (`<svg class="viz-svg">…</svg>`) out of its rendered markup, leaving the legend behind. */
export function svgOf(markup: string): string {
    const start = markup.indexOf('<svg class="viz-svg"');
    const end = start === -1 ? -1 : markup.indexOf('</svg>', start);

    if (start === -1 || end === -1) throw new Error('No <svg> in the rendered field. Did its input fail validation?');

    return markup.slice(start, end + '</svg>'.length);
}

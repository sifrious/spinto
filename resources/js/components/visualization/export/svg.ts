import type { EntryKind, GraphNodeKind, Tone } from '../../../contracts/spinto';

/*
 * What every exported image shares: the light theme's design tokens as hex (resources/css/app.css), the system font
 * stacks, escaping, and text that fits its box. An image is a standalone SVG document drawn with presentation
 * attributes only, no `style` and no class, so it looks the same in a file viewer, in an <img>, and on paper.
 */

/** Zinc, the neutral scale. */
export const zinc = {
    50: '#fafafa',
    100: '#f4f4f5',
    200: '#e4e4e7',
    300: '#d4d4d8',
    400: '#a1a1aa',
    500: '#71717a',
    600: '#52525b',
    700: '#3f3f46',
    900: '#18181b',
} as const;

/** Text in a tone's colour: `--color-tone-*`, which reach WCAG AA on white. */
export const toneText: Record<Tone, string> = {
    neutral: zinc[600],
    info: '#0369a1',
    success: '#15803d',
    warning: '#92400e',
    danger: '#b91c1c',
};

/** A tone's mark: the accent bar on a node and the fill of a duration bar. */
export const toneFill: Record<Tone, string> = {
    neutral: zinc[400],
    info: '#0ea5e9',
    success: '#22c55e',
    warning: '#f59e0b',
    danger: '#ef4444',
};

/** The small dot beside a status word. */
export const toneDot: Record<Tone, string> = {
    neutral: zinc[400],
    info: '#0ea5e9',
    success: '#16a34a',
    warning: '#f59e0b',
    danger: '#dc2626',
};

export const FONT_SANS = "ui-sans-serif, system-ui, -apple-system, BlinkMacSystemFont, 'Segoe UI', Roboto, 'Helvetica Neue', Arial, sans-serif";
export const FONT_MONO = "ui-monospace, 'SF Mono', SFMono-Regular, Menlo, Monaco, Consolas, 'Liberation Mono', monospace";

/** Text for an XML attribute or element. */
export function escapeXml(text: string): string {
    return text.replace(/&/g, '&amp;').replace(/</g, '&lt;').replace(/>/g, '&gt;').replace(/"/g, '&quot;').replace(/'/g, '&apos;');
}

/** About how wide a run of text draws, in pixels: system fonts average a little over half their size per glyph. */
export function textWidth(text: string, size: number, mono = false): number {
    return [...text].length * size * (mono ? 0.6 : 0.56);
}

/** `text`, shortened with an ellipsis to fit `width` pixels. */
export function fit(text: string, width: number, size: number, mono = false): string {
    if (textWidth(text, size, mono) <= width) return text;

    const glyphs = [...text];
    const keep = Math.max(1, Math.floor(width / (size * (mono ? 0.6 : 0.56))) - 1);

    return `${glyphs.slice(0, keep).join('').trimEnd()}…`;
}

const round = (value: number) => Math.round(value * 100) / 100;

export type TextOptions = {
    size?: number;
    weight?: 400 | 500 | 600;
    fill?: string;
    mono?: boolean;
    anchor?: 'start' | 'middle' | 'end';
    italic?: boolean;
};

/** One line of text, with its baseline at `y`. */
export function text(
    x: number,
    y: number,
    content: string,
    { size = 12, weight = 400, fill = zinc[900], mono = false, anchor = 'start', italic = false }: TextOptions = {},
): string {
    const attributes = [
        `x="${round(x)}"`,
        `y="${round(y)}"`,
        `font-family="${escapeXml(mono ? FONT_MONO : FONT_SANS)}"`,
        `font-size="${size}"`,
        weight !== 400 ? `font-weight="${weight}"` : '',
        `fill="${fill}"`,
        anchor !== 'start' ? `text-anchor="${anchor}"` : '',
        italic ? 'font-style="italic"' : '',
    ].filter(Boolean);

    return `<text ${attributes.join(' ')}>${escapeXml(content)}</text>`;
}

/** A status word in its tone, after a dot, as `StatusWord` draws it. Returns the markup and how wide it is. */
export function statusWord(x: number, y: number, label: string, tone: Tone, size = 12): { markup: string; width: number } {
    const dot = `<circle cx="${round(x + 3)}" cy="${round(y - size * 0.32)}" r="3" fill="${toneDot[tone]}"/>`;

    return {
        markup: dot + text(x + 10, y, label, { size, fill: toneText[tone] }),
        width: 10 + textWidth(label, size),
    };
}

export type Heading = { title: string; subtitle?: string };

/** How tall a heading draws above an image's content. */
export const HEADING_HEIGHT = 52;

/** The title and subtitle at the top of a standalone image. */
export function heading(x: number, { title, subtitle }: Heading, width: number): string {
    return text(x, 22, fit(title, width, 15), { size: 15, weight: 600 }) + (subtitle ? text(x, 40, fit(subtitle, width, 12), { size: 12, fill: zinc[500] }) : '');
}

/** A complete SVG document: its size, an accessible title and description, and its content on a white page. */
export function svgDocument({ width, height, title, description, body }: { width: number; height: number; title: string; description?: string; body: string }): string {
    const w = Math.ceil(width);
    const h = Math.ceil(height);

    return [
        `<svg xmlns="http://www.w3.org/2000/svg" width="${w}" height="${h}" viewBox="0 0 ${w} ${h}" role="img" aria-labelledby="spinto-title${description ? ' spinto-desc' : ''}">`,
        `<title id="spinto-title">${escapeXml(title)}</title>`,
        description ? `<desc id="spinto-desc">${escapeXml(description)}</desc>` : '',
        `<rect width="${w}" height="${h}" fill="#ffffff"/>`,
        body,
        '</svg>',
    ].join('');
}

/**
 * A small glyph for an entry or node kind in a 14px box at (x, y), drawn with strokes in `color`. Decorative, as on
 * the screen: the kind word or the label always sits beside it.
 */
export function kindGlyph(kind: EntryKind | GraphNodeKind, x: number, y: number, color: string): string {
    const stroke = `fill="none" stroke="${color}" stroke-width="1.4" stroke-linecap="round" stroke-linejoin="round"`;
    const at = (path: string) => `<g transform="translate(${round(x)} ${round(y)})">${path}</g>`;

    switch (kind) {
        case 'step':
            return at(`<path d="M8 1.5 3 8h4l-1 4.5L11 6H7z" fill="${color}"/>`);
        case 'sleep':
            return at(`<circle cx="7" cy="7" r="5.5" ${stroke}/><path d="M7 4v3l2 1.5" ${stroke}/>`);
        case 'wait':
            return at(`<circle cx="7" cy="7" r="5.5" ${stroke}/><path d="M5.6 5v4M8.4 5v4" ${stroke}/>`);
        case 'inbox':
            return at(`<path d="M1.5 8.5h3l1 1.8h3l1-1.8h3M2.5 3.5h9l1 5v3h-11v-3z" ${stroke}/>`);
        case 'start':
            return at(`<path d="M4 2.5v9l7.5-4.5z" fill="${color}"/>`);
        case 'end':
            return at(`<path d="M3.5 12.5v-10M3.5 3h7l-1.5 2.5 1.5 2.5h-7" ${stroke}/>`);
        case 'frontier':
            return at(`<circle cx="3" cy="7" r="1.2" fill="${color}"/><circle cx="7" cy="7" r="1.2" fill="${color}"/><circle cx="11" cy="7" r="1.2" fill="${color}"/>`);
        default:
            return at(
                `<circle cx="7" cy="7" r="5.5" ${stroke}/><path d="M5.5 5.5a1.6 1.6 0 1 1 2.2 1.5c-.5.2-.7.6-.7 1v.3" ${stroke}/><circle cx="7" cy="10.3" r=".7" fill="${color}"/>`,
            );
    }
}

/** A data: URL for an SVG document, which the pages' content security policy allows in an <img>. */
export function svgDataUrl(svg: string): string {
    return `data:image/svg+xml;charset=utf-8,${encodeURIComponent(svg)}`;
}

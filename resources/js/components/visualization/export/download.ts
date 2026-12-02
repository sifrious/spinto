import { svgDataUrl } from './svg';

/*
 * Saving an exported image. The SVG is the file `standaloneSvg` wraps; the PNG is that file, light, drawn onto a
 * canvas at twice its size in the browser, so no image library ships with Spinto.
 */

/** An image's file name: `spinto-graph-019ae0b2-20261202-031502.svg`, from what it shows and when Spinto read it. */
export function imageName(what: string, subject: string, readAt: string, extension: 'svg' | 'png'): string {
    const at = new Date(Date.parse(readAt));
    const stamp = Number.isNaN(at.getTime()) ? 'undated' : at.toISOString().slice(0, 19).replace(/[-:]/g, '').replace('T', '-');
    const safe = subject.replace(/[^A-Za-z0-9-]/g, '').slice(0, 8);

    return `spinto-${what}${safe ? `-${safe}` : ''}-${stamp}.${extension}`;
}

/** The size an SVG document declares on its root element. */
export function svgSize(svg: string): { width: number; height: number } {
    const root = svg.slice(0, svg.indexOf('>'));
    const width = Number(/\swidth="([\d.]+)"/.exec(root)?.[1] ?? 0);
    const height = Number(/\sheight="([\d.]+)"/.exec(root)?.[1] ?? 0);

    return { width, height };
}

/** The SVG drawn at `scale` times its size, as a PNG. */
export async function rasterize(svg: string, scale = 2): Promise<Blob> {
    const { width, height } = svgSize(svg);
    const image = new Image();
    image.src = svgDataUrl(svg);
    await image.decode();

    const canvas = document.createElement('canvas');
    canvas.width = Math.ceil(width * scale);
    canvas.height = Math.ceil(height * scale);
    const context = canvas.getContext('2d');

    if (!context) throw new Error('This browser has no 2D canvas to draw the image on.');

    context.scale(scale, scale);
    context.drawImage(image, 0, 0, width, height);

    return new Promise((resolve, reject) => canvas.toBlob((blob) => (blob ? resolve(blob) : reject(new Error('The browser could not encode the PNG.'))), 'image/png'));
}

/** Saves `blob` as a download named `name`. */
export function save(blob: Blob, name: string): void {
    const url = URL.createObjectURL(blob);
    const link = document.createElement('a');
    link.href = url;
    link.download = name;
    link.hidden = true;
    document.body.append(link);
    link.click();
    link.remove();
    setTimeout(() => URL.revokeObjectURL(url), 1000);
}

export function saveSvg(svg: string, name: string): void {
    save(new Blob([svg], { type: 'image/svg+xml' }), name);
}

export async function savePng(svg: string, name: string, scale = 2): Promise<void> {
    save(await rasterize(svg, scale), name);
}

import type { Tone } from '../../../contracts/spinto';
import type { EvidenceClass } from '../core/evidence';
import { horizontalCurve, type Point, textWidth } from '../core/geometry';
import { type Issue, duplicateIds, overLimit, unknownEndpoints } from '../core/validate';

/**
 * Layers: things arranged in columns, with links only between neighbouring columns. Labelled members are drawn as
 * chips, unlabelled ones as small circles, like the units of a neural network. Use it when each column is a kind of
 * thing and the links say which one reached which: a job attempt, the workflow advance inside it, the step tries
 * inside that.
 *
 * Only the links given are drawn. A layer view never fills in every possible link to look complete.
 */

export interface LayerMember {
    id: string;
    label?: string;
    tone?: Tone | 'accent';
}

export interface Layer {
    id: string;
    label: string;
    members: LayerMember[];
}

export interface LayerLink {
    id?: string;
    from: string;
    to: string;
    evidence?: EvidenceClass;
}

export interface LayerInput {
    layers: Layer[];
    links: LayerLink[];
    width?: number;
}

export interface PlacedLayerMember {
    member: LayerMember;
    layer: string;
    x: number;
    y: number;
    width: number;
    height: number;
    /** Where links leave and arrive. */
    left: Point;
    right: Point;
}

export interface PlacedLayerLink {
    id: string;
    link: LayerLink;
    points: Point[];
}

export interface LayerLayout {
    members: PlacedLayerMember[];
    links: PlacedLayerLink[];
    headers: { id: string; label: string; x: number }[];
    width: number;
    height: number;
    order: string[];
    issues: Issue[];
}

export const LAYER_LIMIT = 80;
const PADDING = 24;
const HEADER = 28;
const SPACING = 36;
const CHIP = 28;
const UNIT = 7;

export const linkId = (link: LayerLink) => link.id ?? `${link.from}->${link.to}`;

export function layoutLayers(input: LayerInput): LayerLayout {
    const { layers, links, width = 960 } = input;
    const members = layers.flatMap((layer) => layer.members);
    const column = new Map(layers.flatMap((layer, index) => layer.members.map((member) => [member.id, index] as const)));
    const issues = [
        ...duplicateIds(layers, 'layers'),
        ...duplicateIds(members, 'members'),
        ...unknownEndpoints(new Set(members.map((member) => member.id)), links, 'links'),
        ...links.flatMap((link, index) =>
            column.has(link.from) && column.has(link.to) && column.get(link.to)! - column.get(link.from)! !== 1
                ? [{ code: 'VIZ_LAYER_SKIP', path: `links[${index}]`, message: 'A layer link joins neighbouring columns only, left to right.' }]
                : [],
        ),
        ...overLimit(members.length, LAYER_LIMIT, 'members', 'layers'),
    ];

    if (issues.length > 0 || layers.length === 0) return { members: [], links: [], headers: [], width: 0, height: 0, order: [], issues };

    const widths = layers.map((layer) => Math.max(2 * UNIT, ...layer.members.map((member) => (member.label ? textWidth(member.label, 11, true) + 28 : 2 * UNIT))));
    const tallest = Math.max(...layers.map((layer) => layer.members.length));
    const height = PADDING * 2 + HEADER + Math.max(1, tallest - 1) * SPACING + CHIP;
    const gap = Math.max(48, (width - 2 * PADDING - widths.reduce((sum, value) => sum + value, 0)) / Math.max(layers.length - 1, 1));
    const placed: PlacedLayerMember[] = [];
    const headers: LayerLayout['headers'] = [];
    let x = PADDING;

    layers.forEach((layer, index) => {
        const columnWidth = widths[index]!;
        const span = (layer.members.length - 1) * SPACING;
        const top = PADDING + HEADER + CHIP / 2 + ((tallest - 1) * SPACING - span) / 2;

        headers.push({ id: layer.id, label: layer.label, x: x + columnWidth / 2 });
        layer.members.forEach((member, slot) => {
            const cy = top + slot * SPACING;

            if (member.label) {
                placed.push({ member, layer: layer.id, x, y: cy - CHIP / 2, width: columnWidth, height: CHIP, left: [x, cy], right: [x + columnWidth, cy] });
            } else {
                const cx = x + columnWidth / 2;
                placed.push({ member, layer: layer.id, x: cx - UNIT, y: cy - UNIT, width: 2 * UNIT, height: 2 * UNIT, left: [cx - UNIT, cy], right: [cx + UNIT, cy] });
            }
        });
        x += columnWidth + gap;
    });

    const byId = new Map(placed.map((entry) => [entry.member.id, entry]));
    const placedLinks = links.map((link) => ({ id: linkId(link), link, points: horizontalCurve(byId.get(link.from)!.right, byId.get(link.to)!.left) }));

    return {
        members: placed,
        links: placedLinks,
        headers,
        width: Math.ceil(x - gap + PADDING),
        height: Math.ceil(height),
        order: [...layers.map((layer) => layer.id), ...placed.map((entry) => entry.member.id)],
        issues: [],
    };
}

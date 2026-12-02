/**
 * Deterministic randomness. A layout that needs jitter draws it from a seed made of the ids it lays out, so the same
 * records always land in the same places, in tests, in the browser and in an exported image.
 */

/** FNV-1a, 32 bits: a stable number for a string. */
export function hash(text: string): number {
    let value = 0x811c9dc5;

    for (let index = 0; index < text.length; index++) {
        value ^= text.charCodeAt(index);
        value = Math.imul(value, 0x01000193) >>> 0;
    }

    return value;
}

/** mulberry32: a small generator that returns the same sequence for the same seed, between 0 and 1. */
export function seeded(seed: number): () => number {
    let state = seed >>> 0;

    return () => {
        state = (state + 0x6d2b79f5) >>> 0;
        let t = state;
        t = Math.imul(t ^ (t >>> 15), t | 1);
        t ^= t + Math.imul(t ^ (t >>> 7), t | 61);

        return ((t ^ (t >>> 14)) >>> 0) / 4294967296;
    };
}

/** A number between 0 and 1 for one id, the same every time. */
export function unit(id: string): number {
    return hash(id) / 4294967296;
}

/**
 * Motion is a list of cues over marks that already exist. A cue reveals a mark, emphasises it, traces a line, or sends
 * a pulse along one. Nothing is ever taken away, so the last frame shows everything the moving version showed.
 *
 * Every frame is a pure function of a timestamp: `sample(motion, at)` answers how each mark looks at `at`
 * milliseconds. The same function drives a page, a scrubber, an exported frame and a test, and reduced motion is
 * simply the settled frame.
 *
 * A motion says what its timing means. `observed` motion replays recorded timestamps, scaled by `speed`. `conceptual`
 * motion is an explanation drawn by hand. A view says which one it is showing, so an illustration is never read as a
 * recording.
 */

export type CueEffect = 'reveal' | 'emphasise' | 'trace' | 'pulse';
export type MotionBasis = 'observed' | 'conceptual';

export interface Cue {
    /** The id of the mark: a node, an edge, a cluster or an interval. */
    target: string;
    effect: CueEffect;
    /** Milliseconds from the start of the motion. */
    at: number;
    duration: number;
}

export interface Motion {
    basis: MotionBasis;
    cues: Cue[];
    /** Milliseconds until the motion settles. */
    length: number;
    /** For observed motion: how many recorded milliseconds pass per shown millisecond. */
    speed?: number;
    /** When set, time after `length` wraps back to this point, so pulses keep running without re-hiding anything. */
    loopFrom?: number;
}

export interface MarkState {
    /** 0 before a reveal, 1 once revealed. */
    visible: number;
    /** 0 at rest, rising to 1 and back during an emphasis. */
    emphasis: number;
    /** How much of a traced line is drawn, 0 to 1. */
    progress: number;
    /** Where a pulse is along its line, 0 to 1, or null when no pulse is travelling. */
    travelling: number | null;
}

export const settled: MarkState = { visible: 1, emphasis: 0, progress: 1, travelling: null };

const clamp = (value: number) => Math.min(1, Math.max(0, value));
const ease = (t: number) => 1 - Math.pow(1 - t, 3);

/** The time a motion shows at `at`, after looping. */
export function effectiveTime(motion: Motion, at: number): number {
    if (at <= motion.length || motion.loopFrom === undefined || motion.loopFrom >= motion.length) return Math.max(0, at);

    const span = motion.length - motion.loopFrom;

    return motion.loopFrom + ((at - motion.length) % span);
}

/**
 * How every mark looks at `at`. Marks without cues are at rest. Passing `null` for the motion, or `reducedMotion`,
 * gives the settled frame.
 */
export function sample(motion: Motion | null, at: number, { reducedMotion = false } = {}): (target: string) => MarkState {
    if (!motion || reducedMotion) return () => settled;

    const time = effectiveTime(motion, at);
    const byTarget = new Map<string, Cue[]>();

    for (const cue of motion.cues) byTarget.set(cue.target, [...(byTarget.get(cue.target) ?? []), cue]);

    const states = new Map<string, MarkState>();

    for (const [target, cues] of byTarget) {
        let visible = 1;
        let emphasis = 0;
        let progress = 1;
        let travelling: number | null = null;
        const reveals = cues.filter((cue) => cue.effect === 'reveal');

        if (reveals.length > 0) {
            const first = reveals.reduce((a, b) => (a.at <= b.at ? a : b));
            visible = ease(clamp((time - first.at) / Math.max(first.duration, 1)));
        }

        for (const cue of cues) {
            const t = (time - cue.at) / Math.max(cue.duration, 1);

            if (cue.effect === 'emphasise' && t >= 0 && t <= 1) emphasis = Math.max(emphasis, Math.sin(Math.PI * t));
            if (cue.effect === 'trace') progress = Math.min(progress, ease(clamp(t)));
            if (cue.effect === 'pulse' && t >= 0 && t <= 1) travelling = t;
        }

        states.set(target, { visible, emphasis, progress, travelling });
    }

    return (target) => states.get(target) ?? settled;
}

/**
 * Cues that reveal marks one after another in reading order, each line traced once both its ends are showing. The
 * default motion for a conceptual figure.
 */
export function revealInOrder(order: string[], links: { id: string; from: string; to: string }[], { step = 140, duration = 420 } = {}): Motion {
    const cues: Cue[] = [];
    const shownAt = new Map<string, number>();

    order.forEach((id, index) => {
        shownAt.set(id, index * step);
        cues.push({ target: id, effect: 'reveal', at: index * step, duration });
    });

    for (const link of links) {
        const at = Math.max(shownAt.get(link.from) ?? 0, shownAt.get(link.to) ?? 0) + step;
        cues.push({ target: link.id, effect: 'trace', at, duration: duration + 200 });
    }

    const length = Math.max(0, ...cues.map((cue) => cue.at + cue.duration));

    return { basis: 'conceptual', cues, length };
}

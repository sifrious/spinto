import { useEffect, useRef, useState } from 'react';

export interface Playhead {
    /** Milliseconds into the motion. */
    at: number;
    playing: boolean;
    play: () => void;
    pause: () => void;
    seek: (at: number) => void;
}

/**
 * A clock for a motion: plays from 0 to `length` milliseconds and stops there, or keeps going when `loop` is set (the
 * motion decides what looping shows). Under reduced motion it never runs and sits at the end, so the settled frame is
 * what the reader sees.
 */
export function usePlayhead(length: number, { autoplay = true, loop = false, reducedMotion = false } = {}): Playhead {
    const [at, setAt] = useState(reducedMotion ? length : 0);
    const [playing, setPlaying] = useState(autoplay && !reducedMotion);
    const origin = useRef<number | null>(null);
    const from = useRef(0);

    useEffect(() => {
        if (reducedMotion) {
            setPlaying(false);
            setAt(length);
        }
    }, [reducedMotion, length]);

    useEffect(() => {
        if (!playing) return;

        let frame = 0;
        origin.current = null;

        const tick = (now: number) => {
            origin.current ??= now - from.current;
            const next = now - origin.current;

            if (!loop && next >= length) {
                setAt(length);
                from.current = length;
                setPlaying(false);

                return;
            }

            setAt(next);
            from.current = next;
            frame = requestAnimationFrame(tick);
        };

        frame = requestAnimationFrame(tick);

        return () => cancelAnimationFrame(frame);
    }, [playing, length, loop]);

    return {
        at,
        playing,
        play: () => {
            if (reducedMotion) return;
            if (!loop && from.current >= length) from.current = 0;
            setPlaying(true);
        },
        pause: () => setPlaying(false),
        seek: (next: number) => {
            from.current = Math.max(0, Math.min(next, length));
            origin.current = null;
            setAt(from.current);
        },
    };
}

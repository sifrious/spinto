import { useEffect, useMemo, useState } from 'react';
import type { RunDetail } from '../../../contracts/spinto';
import { formatDuration } from '../../ui/format';
import { frameAt, replayMoments, replaySpan } from '../projections/replay';
import { runNetwork } from '../projections/runNetwork';
import { runTimeline } from '../projections/runTimeline';
import { NetworkField } from './NetworkField';
import { TimelineField } from './TimelineField';
import { usePlayhead } from './usePlayhead';

const speeds = [1, 4, 16, 60];

export interface ReplayViewProps {
    detail: RunDetail;
    reducedMotion?: boolean;
    dark?: boolean;
    /** Start somewhere other than the end, in milliseconds since the epoch. */
    initial?: number;
    autoplay?: boolean;
}

/**
 * A run replayed from its recorded times: the graph and the timeline show the run as it stood at the cursor, and the
 * controls play, pause, step between recorded moments and scrub. Nothing the store didn't record is shown, and the
 * speed is always on screen. Under reduced motion it opens at the end and only moves when the reader moves it.
 */
export function ReplayView({ detail, reducedMotion = false, dark, initial, autoplay = false }: ReplayViewProps) {
    const { start, end } = useMemo(() => replaySpan(detail), [detail]);
    const moments = useMemo(() => replayMoments(detail), [detail]);
    const [speed, setSpeed] = useState(4);
    const span = Math.max(end - start, 1);
    const playhead = usePlayhead(span / speed, { autoplay: autoplay && initial === undefined, reducedMotion });
    const [cursor, setCursor] = useState(initial ?? (autoplay && !reducedMotion ? start : end));

    useEffect(() => {
        if (playhead.playing) setCursor(start + playhead.at * speed);
    }, [playhead.at, playhead.playing, speed, start]);

    const frame = useMemo(() => frameAt(detail, cursor), [detail, cursor]);
    const network = useMemo(() => runNetwork(detail, frame), [detail, frame]);
    const timeline = useMemo(() => runTimeline(detail, end), [detail, end]);
    const seek = (to: number) => {
        const clamped = Math.min(end, Math.max(start, to));
        setCursor(clamped);
        playhead.seek((clamped - start) / speed);
    };
    const step = (direction: 1 | -1) => {
        const next = direction === 1 ? moments.find((moment) => moment > cursor) : [...moments].reverse().find((moment) => moment < cursor);

        if (next !== undefined) seek(next);
    };
    const offset = formatDuration(Math.max(0, cursor - start));
    const what = frame.last ? `${frame.last.label}` : 'before the run was created';

    return (
        <div className="viz-replay" data-viz="replay">
            <NetworkField
                input={network}
                title={`${detail.run.workflow}, replayed`}
                description={`As the store recorded it, ${offset} after the run was created: ${what}.`}
                motion={{ basis: 'observed', cues: [], length: 0, speed }}
                reducedMotion={reducedMotion}
                dark={dark}
            />
            <div style={{ height: 16 }} />
            <TimelineField input={timeline} cursor={cursor} title="Recorded times" description="Each entry from when it was reached to when it finished." reducedMotion={reducedMotion} dark={dark} />
            <div className={`viz${dark ? ' viz-dark' : ''}`}>
                <div className="viz-controls" role="group" aria-label="Replay controls">
                    <button type="button" onClick={() => step(-1)} aria-label="Previous recorded moment">
                        ←
                    </button>
                    {playhead.playing ? (
                        <button type="button" onClick={playhead.pause}>
                            Pause
                        </button>
                    ) : (
                        <button
                            type="button"
                            disabled={reducedMotion}
                            onClick={() => {
                                if (cursor >= end) seek(start);
                                playhead.play();
                            }}
                        >
                            Play
                        </button>
                    )}
                    <button type="button" onClick={() => step(1)} aria-label="Next recorded moment">
                        →
                    </button>
                    <input type="range" min={start} max={end} step={1} value={cursor} onChange={(event) => seek(Number(event.target.value))} aria-label="Time in the run" aria-valuetext={`${offset} after the run was created`} />
                    <label>
                        Speed{' '}
                        <select
                            value={speed}
                            onChange={(event) => {
                                const next = Number(event.target.value);

                                // Keep the run where it is: the playhead counts playback time, which a new speed rescales.
                                setSpeed(next);
                                playhead.seek((cursor - start) / next);
                            }}
                        >
                            {speeds.map((value) => (
                                <option key={value} value={value}>
                                    ×{value}
                                </option>
                            ))}
                        </select>
                    </label>
                    <output aria-live="polite">+{offset}</output>
                </div>
            </div>
        </div>
    );
}

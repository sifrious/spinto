import { Badge, Button, Text } from '@fluxui-dev/react';
import { ChevronLeftIcon, ChevronRightIcon, PauseIcon, PlayIcon } from '@fluxui-dev/react/icons';
import { useEffect, useMemo, useState } from 'react';
import type { RunDetail } from '../../contracts/spinto';
import { formatOffset } from '../ui';
import { lastRecorded, replayStops } from './replay';

/** Playback speeds, as multiples of real time. */
const SPEEDS = [1, 4, 16, 60] as const;

interface ReplayControlsProps {
    /** The run as read: the replay's stops come from its recorded times. */
    detail: RunDetail;
    /** The moment shown, in milliseconds since the epoch. */
    at: number;
    onMove: (at: number) => void;
    reducedMotion: boolean;
}

/** Marks a part of the run page that a replay doesn't move: it shows the run as Spinto read it. */
export function AsRead() {
    return (
        <Badge size="sm" color="zinc" data-as-read>
            As read, not replayed
        </Badge>
    );
}

/**
 * Moves a replay between the run's recorded moments (SPEC R90): back, play or pause, forward, a slider over every
 * moment, and the speed, which stays on screen. Playing waits the real time between two moments divided by the speed,
 * and draws nothing between them. Under reduced motion it doesn't play; the reader steps or drags instead (R91).
 */
export function ReplayControls({ detail, at, onMove, reducedMotion }: ReplayControlsProps) {
    const stops = useMemo(() => replayStops(detail), [detail]);
    const [speed, setSpeed] = useState<number>(4);
    const [playing, setPlaying] = useState(false);
    const index = Math.max(0, stops.findLastIndex((stop) => stop <= at));
    const last = stops.length - 1;
    const moment = stops[index]!;
    const offset = formatOffset(moment - stops[0]!);
    const event = lastRecorded(detail, moment);
    const what = index === last ? 'the run as read' : (event?.label ?? 'before anything was recorded');

    useEffect(() => {
        if (!playing) return;

        if (reducedMotion || index >= last) {
            setPlaying(false);

            return;
        }

        const timer = window.setTimeout(() => onMove(stops[index + 1]!), (stops[index + 1]! - moment) / speed);

        return () => window.clearTimeout(timer);
    }, [playing, reducedMotion, index, last, moment, speed, stops, onMove]);

    return (
        <div className="space-y-2 rounded-lg border border-zinc-200 p-3 dark:border-zinc-700" data-replay={moment}>
            <div className="flex flex-wrap items-center gap-x-3 gap-y-2" role="group" aria-label="Replay controls">
                <div className="flex items-center gap-1">
                    <Button size="xs" variant="ghost" icon={ChevronLeftIcon} aria-label="Previous recorded moment" disabled={index === 0} onClick={() => onMove(stops[index - 1]!)} />
                    {playing ? (
                        <Button size="xs" variant="filled" icon={PauseIcon} onClick={() => setPlaying(false)}>
                            Pause
                        </Button>
                    ) : (
                        <Button
                            size="xs"
                            variant="filled"
                            icon={PlayIcon}
                            disabled={reducedMotion}
                            onClick={() => {
                                if (index >= last) onMove(stops[0]!);
                                setPlaying(true);
                            }}
                        >
                            Play
                        </Button>
                    )}
                    <Button size="xs" variant="ghost" icon={ChevronRightIcon} aria-label="Next recorded moment" disabled={index >= last} onClick={() => onMove(stops[index + 1]!)} />
                </div>
                <input
                    type="range"
                    min={0}
                    max={last}
                    step={1}
                    value={index}
                    onChange={(change) => onMove(stops[Number(change.target.value)]!)}
                    aria-label="Recorded moment"
                    aria-valuetext={`${offset}, ${what}`}
                    className="h-6 min-w-40 flex-1 cursor-pointer accent-(--color-accent) focus-visible:outline-2 focus-visible:outline-offset-2 focus-visible:outline-zinc-900 dark:focus-visible:outline-white"
                />
                <div className="flex items-center gap-1" role="group" aria-label="Playback speed">
                    <span aria-hidden="true" className="pe-1 text-xs text-zinc-500 dark:text-zinc-400">
                        Speed
                    </span>
                    {SPEEDS.map((value) => (
                        <Button key={value} size="xs" variant={speed === value ? 'filled' : 'ghost'} aria-pressed={speed === value} onClick={() => setSpeed(value)}>
                            <span className="sr-only">Speed </span>×{value}
                        </Button>
                    ))}
                </div>
            </div>
            <Text size="sm" className="text-zinc-600 dark:text-zinc-300">
                <output aria-live="polite">
                    <span className="font-mono tabular-nums">{offset}</span>: {what}.
                </output>{' '}
                <span className="text-zinc-500 dark:text-zinc-400">
                    Moment {index + 1} of {stops.length}, at ×{speed} speed.{reducedMotion && ' Playback is off because your system asks for reduced motion; step or drag instead.'} Only
                    the graph and the timeline are replayed. The run’s header, the inspector and Job attempts, each marked “As read”, show the run as Spinto read it.
                </span>
            </Text>
        </div>
    );
}

import { describe, expect, it } from 'vitest';
import { between, formatBytes, formatClock, formatDateTime, formatDuration, formatOffset, formatRelative, formatTries, formatUtc, shortId } from './format';

describe('formatDuration', () => {
    it.each([
        [0, '0 ms'],
        [3, '3 ms'],
        [999, '999 ms'],
        [1000, '1.0 s'],
        [18045, '18.0 s'],
        [30003, '30.0 s'],
        [59999, '59.9 s'],
        [64000, '1 m 4 s'],
        [128667, '2 m 8 s'],
        [2 * 3600_000 + 5 * 60_000, '2 h 5 m'],
        [7 * 86_400_000, '7 d 0 h'],
        [-5, '0 ms'],
    ])('%i ms reads as %s', (ms, expected) => {
        expect(formatDuration(ms)).toBe(expected);
    });

    it('never rounds a duration up past what was recorded', () => {
        expect(formatDuration(1999)).toBe('1.9 s');
    });
});

describe('formatOffset', () => {
    it('shows milliseconds under a minute', () => {
        expect(formatOffset(3017)).toBe('+3.017 s');
        expect(formatOffset(0)).toBe('+0.000 s');
    });

    it('switches to minutes after a minute', () => {
        expect(formatOffset(86_635)).toBe('+1 m 26 s');
    });

    it('marks offsets before the start', () => {
        expect(formatOffset(-1500)).toBe('−1.500 s');
    });
});

describe('times', () => {
    const at = '2026-12-02T03:23:35.724145Z';

    it('formats a clock time with milliseconds', () => {
        expect(formatClock(at, { timeZone: 'UTC' })).toBe('03:23:35.724');
    });

    it('formats a date and time', () => {
        expect(formatDateTime(at, { timeZone: 'UTC' })).toBe('Dec 2, 2026, 03:23:35');
    });

    it('formats the UTC timestamp for datetime attributes', () => {
        expect(formatUtc(at)).toBe('2026-12-02T03:23:35.724Z');
    });

    it('leaves text that is not a timestamp alone', () => {
        expect(formatClock('soon')).toBe('soon');
        expect(formatDateTime('soon')).toBe('soon');
    });

    it('measures between two timestamps', () => {
        expect(between('2026-12-02T03:23:38.780832Z', '2026-12-02T03:23:56.826071Z')).toBe(18046);
    });

    it('describes times relative to now', () => {
        const now = Date.parse('2026-12-02T03:23:40Z');

        expect(formatRelative('2026-12-02T03:23:36Z', now)).toBe('4 s ago');
        expect(formatRelative('2026-12-02T03:23:43.78Z', now)).toBe('in 3 s');
        expect(formatRelative('2026-12-09T03:23:40Z', now)).toBe('in 7 d 0 h');
        expect(formatRelative('2026-12-02T03:23:40.2Z', now)).toBe('just now');
    });
});

describe('sizes and counts', () => {
    it('formats bytes', () => {
        expect(formatBytes(110)).toBe('110 B');
        expect(formatBytes(65536)).toBe('64.0 KB');
        expect(formatBytes(3 * 1024 * 1024)).toBe('3.0 MB');
    });

    it('formats tries', () => {
        expect(formatTries(1)).toBe('1 try');
        expect(formatTries(3)).toBe('3 tries');
    });

    it('shortens long IDs and keeps short ones', () => {
        expect(shortId('01a234c7-65e3-7c96-8b40-f1ee6d1bd59e')).toBe('…f1ee6d1bd59e');
        expect(shortId('run-1')).toBe('run-1');
    });
});

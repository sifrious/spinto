import { describe, expect, it } from 'vitest';
import { between, formatBytes, formatClock, formatDateTime, formatDuration, formatOffset, formatRelative, formatUtc, isOverdue, isoDuration, scheduledPhrase } from './format';

describe('formatDuration', () => {
    it.each([
        [0, '0ms'],
        [3, '3ms'],
        [450, '450ms'],
        [999, '999ms'],
        [1000, '1.0s'],
        [1_200, '1.2s'],
        [18_000, '18.0s'],
        [18_045, '18.0s'],
        [30_003, '30.0s'],
        [59_999, '59.9s'],
        [64_000, '1m 04s'],
        [123_000, '2m 03s'],
        [128_667, '2m 08s'],
        [2 * 3_600_000 + 5 * 60_000, '2h 05m'],
        [(3 * 24 + 4) * 3_600_000, '3d 4h'],
        [7 * 86_400_000, '7d 0h'],
        [-5, '0ms'],
    ])('formats %i ms as %s', (ms, expected) => {
        expect(formatDuration(ms)).toBe(expected);
    });

    it('never rounds a duration up past what was recorded', () => {
        expect(formatDuration(1999)).toBe('1.9s');
        expect(formatDuration(59_960)).toBe('59.9s');
    });

    it('writes an ISO 8601 duration for the datetime attribute', () => {
        expect(isoDuration(1234)).toBe('PT1.234S');
        expect(isoDuration(18_000)).toBe('PT18S');
    });
});

describe('formatOffset', () => {
    it('shows milliseconds under a minute', () => {
        expect(formatOffset(3017)).toBe('+3.017s');
        expect(formatOffset(0)).toBe('+0.000s');
    });

    it('switches to minutes after a minute', () => {
        expect(formatOffset(86_635)).toBe('+1m 26s');
    });

    it('marks offsets before the start', () => {
        expect(formatOffset(-1500)).toBe('−1.500s');
    });
});

describe('formatRelative', () => {
    const now = Date.parse('2026-12-01T12:00:00Z');

    it('tells past from future', () => {
        expect(formatRelative(now - 120_000, now)).toBe('2 minutes ago');
        expect(formatRelative(now + 240_000, now)).toBe('in 4 minutes');
        expect(formatRelative(now - 13_000, now)).toBe('13 seconds ago');
    });

    it('reads stored timestamps, and leaves text that is not one alone', () => {
        expect(formatRelative('2026-12-08T12:00:00Z', now)).toBe('in 7 days');
        expect(formatRelative('soon', now)).toBe('soon');
    });

    it('calls the last ten seconds just now, since the clock ticks every ten', () => {
        expect(formatRelative('2026-12-01T11:59:56Z', now)).toBe('just now');
        expect(formatRelative('2026-12-01T12:00:00.2Z', now)).toBe('in a few seconds');
    });
});

describe('scheduledPhrase', () => {
    const at = '2026-12-02T03:58:31Z';

    it('says when a planned time is coming, or that it has passed', () => {
        expect(scheduledPhrase(at, Date.parse('2026-12-02T03:57:31Z'))).toBe('in 1 minute');
        expect(scheduledPhrase(at, Date.parse('2026-12-02T03:58:44Z'))).toBe('was due 13 seconds ago');
        expect(isOverdue(at, Date.parse('2026-12-02T03:58:30Z'))).toBe(false);
        expect(isOverdue(at, Date.parse('2026-12-02T03:58:31Z'))).toBe(true);
    });

    it('puts the words for what happens before it', () => {
        expect(scheduledPhrase(at, Date.parse('2026-12-02T03:57:31Z'), 'wakes', 'wake was due')).toBe('wakes in 1 minute');
        expect(scheduledPhrase(at, Date.parse('2026-12-02T04:00:31Z'), 'wakes', 'wake was due')).toBe('wake was due 2 minutes ago');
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

    it('formats the instant in UTC to the millisecond', () => {
        expect(formatUtc(at)).toBe('2026-12-02 03:23:35.724 UTC');
        expect(formatUtc(Date.parse(at))).toBe('2026-12-02 03:23:35.724 UTC');
    });

    it('leaves text that is not a timestamp alone', () => {
        expect(formatClock('soon')).toBe('soon');
        expect(formatDateTime('soon')).toBe('soon');
        expect(formatUtc('soon')).toBe('soon');
    });

    it('measures between two timestamps', () => {
        expect(between('2026-12-02T03:23:38.780832Z', '2026-12-02T03:23:56.826071Z')).toBe(18046);
    });
});

describe('formatBytes', () => {
    it('formats bytes', () => {
        expect(formatBytes(110)).toBe('110 B');
        expect(formatBytes(65536)).toBe('64.0 KB');
        expect(formatBytes(3 * 1024 * 1024)).toBe('3.0 MB');
    });
});

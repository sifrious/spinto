import { describe, expect, it } from 'vitest';
import tree from '../../../../../tests/fixtures/observations.attempt-tree.json';
import workers from '../../../../../tests/fixtures/observations.workers.json';
import type { AttemptTree, Workers } from '../../../contracts/observations';
import { layoutNetwork } from '../fields/networkLayout';
import { layoutTimeline } from '../fields/timelineLayout';
import { attemptNetwork, tryTimeline, workerTimeline } from './observed';

// A run whose worker was killed while it built the welcome pack, serialized by the Rust contract types.
const observed = tree as unknown as AttemptTree;
const sightings = workers as unknown as Workers;

describe('attempt network', () => {
    const network = attemptNetwork(observed);
    const node = (id: string) => network.nodes.find((candidate) => candidate.id === id)!;

    it('nests each job attempt’s advances and each advance’s tries', () => {
        expect(network.nodes.filter((candidate) => candidate.id.startsWith('job:'))).toHaveLength(6);
        expect(network.nodes.filter((candidate) => candidate.id.startsWith('try:'))).toHaveLength(10);
        expect(network.edges.filter((edge) => edge.from === 'advance:0.0').map((edge) => edge.to)).toEqual(['try:0.0.0', 'try:0.0.1', 'try:0.0.2', 'try:0.0.3']);
        expect(layoutNetwork(network).issues).toEqual([]);
    });

    it('keeps the attempt the killed worker never settled as unknown, and its cut-short try as interrupted', () => {
        expect(node('job:3')).toMatchObject({ label: 'Job attempt 1', note: 'outcome unknown', evidence: 'unknown' });
        expect(node('advance:3.0').note).toBe('didn’t end');
        expect(node('try:3.0.1')).toMatchObject({ label: 'build welcome pack', note: 'try 1 · interrupted', tone: 'warning', evidence: 'observed' });
    });

    it('gives the rerun its own marks, though its try reports attempt 1 again', () => {
        expect(node('job:4').label).toBe('Job attempt 2');
        expect(node('try:4.0.0')).toMatchObject({ label: 'build welcome pack', note: 'try 1 · succeeded · 20.0s', tone: 'success' });
    });

    it('puts a job attempt level with the middle of its tries', () => {
        expect(node('job:0').at).toEqual([0, 1.5]);
        expect(node('try:0.0.3').at).toEqual([2, 3]);
        expect(node('job:1').at).toEqual([0, 4]);
    });
});

describe('try timeline', () => {
    const timeline = tryTimeline(observed);

    it('draws every try with an observed end and marks the one without', () => {
        expect(timeline.lanes.map((lane) => lane.label)).toEqual(['validate customer', 'create account', 'create billing profile', 'reserve subdomain', 'provision workspace', 'build welcome pack', 'send welcome email']);
        expect(timeline.intervals.filter((interval) => interval.lane === 'step:provision workspace').map((interval) => interval.label)).toEqual(['try 1', 'try 2', 'try 3']);
        expect(timeline.markers).toEqual([expect.objectContaining({ lane: 'step:build welcome pack', label: 'try 1 interrupted, end not observed', evidence: 'notRecorded' })]);
        expect(layoutTimeline(timeline).issues).toEqual([]);
    });
});

describe('worker timeline', () => {
    const timeline = workerTimeline(sightings);

    it('draws a live worker’s next check-in as scheduled and marks the killed one not seen', () => {
        expect(timeline.intervals.find((interval) => interval.id === 'worker:worker-host:59401:due')!.evidence).toBe('scheduled');
        expect(timeline.markers).toEqual([expect.objectContaining({ label: 'pid 58024 not seen', tone: 'danger' })]);
        expect(layoutTimeline(timeline).issues).toEqual([]);
    });
});

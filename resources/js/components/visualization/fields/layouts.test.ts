import { describe, expect, it } from 'vitest';
import { layoutClusters, memberOffset } from './clusterLayout';
import { layoutLayers } from './layerLayout';
import { layoutNetwork, ranks } from './networkLayout';
import { layoutTimeline, tickStep } from './timelineLayout';

describe('network layout', () => {
    const input = {
        nodes: [
            { id: 'a', label: 'validate customer' },
            { id: 'b', label: 'create billing profile' },
            { id: 'c', label: 'reserve subdomain' },
            { id: 'd', label: 'approval' },
        ],
        edges: [
            { from: 'a', to: 'b' },
            { from: 'a', to: 'c' },
            { from: 'b', to: 'd' },
            { from: 'c', to: 'd' },
        ],
    };

    it('ranks by the longest path, so parallel entries share a rank', () => {
        expect(Object.fromEntries(ranks(input.nodes, input.edges))).toEqual({ a: 0, b: 1, c: 1, d: 2 });
    });

    it('lays out the same way every time', () => {
        expect(layoutNetwork(input)).toEqual(layoutNetwork(input));
    });

    it('keeps the nodes already drawn in place when a later node is added', () => {
        const before = layoutNetwork(input);
        const after = layoutNetwork({ ...input, nodes: [...input.nodes, { id: 'e', label: 'notify' }], edges: [...input.edges, { from: 'd', to: 'e' }] });
        const place = (layout: typeof before, id: string) => layout.nodes.find((node) => node.node.id === id);

        expect(place(after, 'a')!.x).toBe(place(before, 'a')!.x);
        expect(place(after, 'd')!.x).toBe(place(before, 'd')!.x);
    });

    it('refuses to lay out an edge to nothing', () => {
        const layout = layoutNetwork({ ...input, edges: [{ from: 'a', to: 'missing' }] });

        expect(layout.issues.map((issue) => issue.code)).toEqual(['VIZ_LINK_UNKNOWN_END']);
        expect(layout.nodes).toEqual([]);
    });

    it('draws a group around its members', () => {
        const layout = layoutNetwork({ ...input, groups: [{ id: 'g', label: 'Parallel', members: ['b', 'c'] }] });
        const group = layout.groups[0]!;

        for (const id of ['b', 'c']) {
            const node = layout.nodes.find((entry) => entry.node.id === id)!;

            expect(node.x).toBeGreaterThan(group.x);
            expect(node.y + node.height).toBeLessThan(group.y + group.height);
        }
    });
});

describe('cluster layout', () => {
    const members = (count: number) => Array.from({ length: count }, (_, index) => ({ id: `run-${index}`, label: `run ${index}` }));

    it('places a member by its index and id only, so adding runs never moves the ones drawn', () => {
        expect(memberOffset(3, 'run-3')).toEqual(memberOffset(3, 'run-3'));

        const small = layoutClusters({ clusters: [{ id: 'c', label: 'Completed', members: members(10) }] });
        const large = layoutClusters({ clusters: [{ id: 'c', label: 'Completed', members: members(30) }] });
        const shift = [large.clusters[0]!.centre[0] - small.clusters[0]!.centre[0], large.clusters[0]!.centre[1] - small.clusters[0]!.centre[1]];

        small.clusters[0]!.dots.forEach((dot, index) => {
            expect(large.clusters[0]!.dots[index]![0] - dot[0]).toBeCloseTo(shift[0]!, 6);
            expect(large.clusters[0]!.dots[index]![1] - dot[1]).toBeCloseTo(shift[1]!, 6);
        });
    });

    it('asks for a filter rather than drawing thousands of dots', () => {
        expect(layoutClusters({ clusters: [{ id: 'c', label: 'Completed', members: members(601) }] }).issues[0]!.code).toBe('VIZ_OVER_LIMIT');
    });

    it('wraps clusters onto another row past the maximum width', () => {
        const layout = layoutClusters({ maxWidth: 300, clusters: ['a', 'b', 'c'].map((id) => ({ id, label: id, members: members(20).map((member) => ({ ...member, id: `${id}-${member.id}` })) })) });

        expect(new Set(layout.clusters.map((cluster) => cluster.centre[1])).size).toBeGreaterThan(1);
    });
});

describe('layer layout', () => {
    it('only joins neighbouring layers, left to right', () => {
        const layout = layoutLayers({
            layers: [
                { id: 'l1', label: 'Job', members: [{ id: 'job' }] },
                { id: 'l2', label: 'Advance', members: [{ id: 'advance' }] },
                { id: 'l3', label: 'Try', members: [{ id: 'try' }] },
            ],
            links: [{ from: 'job', to: 'try' }],
        });

        expect(layout.issues[0]!.code).toBe('VIZ_LAYER_SKIP');
    });
});

describe('timeline layout', () => {
    const input = {
        now: 10_000,
        lanes: [{ id: 'a', label: 'a' }],
        intervals: [
            { id: 'early', lane: 'a', from: 0, to: 4_000 },
            { id: 'late', lane: 'a', from: 6_000, to: null },
        ],
    };

    it('cuts every lane at the cursor: what hadn’t started isn’t drawn, what was going stops there', () => {
        const layout = layoutTimeline(input, 2_000);

        expect(layout.intervals.map((placed) => placed.interval.id)).toEqual(['early']);
        expect(layout.intervals[0]!.open).toBe(true);
    });

    it('draws an unfinished interval to now, marked open', () => {
        expect(layoutTimeline(input).intervals.find((placed) => placed.interval.id === 'late')!.open).toBe(true);
    });

    it('refuses an interval that ends before it starts', () => {
        expect(layoutTimeline({ ...input, intervals: [{ id: 'x', lane: 'a', from: 5, to: 1 }] }).issues[0]!.code).toBe('VIZ_INTERVAL_BACKWARDS');
    });

    it('moves a marker label down a row when it would touch the one before it', () => {
        const layout = layoutTimeline({ ...input, markers: [{ id: 'm1', at: 4_000, label: 'approval delivered' }, { id: 'm2', at: 4_500, label: 'SIGKILL worker A' }, { id: 'm3', at: 9_000, label: 'done' }] });
        const row = (id: string) => layout.markers.find((placed) => placed.marker.id === id)!.labelY;

        expect(row('m2')).toBeGreaterThan(row('m1'));
        expect(row('m3')).toBe(row('m1'));
        expect(layoutTimeline({ ...input, markers: [{ id: 'm1', at: 4_000, label: 'approval delivered' }, { id: 'm2', at: 4_500, label: 'SIGKILL worker A' }] }, 4_200).markers[0]!.labelY).toBe(row('m1'));
    });

    it('picks round tick steps', () => {
        expect(tickStep(60_000)).toBe(10_000);
        expect(tickStep(129_499)).toBe(50_000);
    });
});

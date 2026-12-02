import { fireEvent, render, screen } from '@testing-library/react';
import { describe, expect, it, vi } from 'vitest';
import completed from '../../../../../tests/fixtures/run-detail.completed.json';
import type { RunDetail } from '../../../contracts/spinto';
import { ClusterField } from './ClusterField';
import { MatrixField } from './MatrixField';
import { NetworkField } from './NetworkField';
import { ReplayView } from './ReplayView';

const network = {
    nodes: [
        { id: 'a', label: 'validate customer', evidence: 'recorded' as const },
        { id: 'b', label: 'approval', note: 'scheduled', evidence: 'scheduled' as const },
    ],
    edges: [{ from: 'a', to: 'b' }],
};

describe('NetworkField', () => {
    it('draws the network and lists its marks in reading order for screen readers', () => {
        render(<NetworkField input={network} title="Shape" description="Two entries." />);

        expect(screen.getByRole('figure').getAttribute('data-viz')).toBe('network');
        expect(screen.getByRole('list', { name: 'Shape, in reading order' }).textContent).toBe('validate customer (recorded)approval, scheduled (scheduled)');
        expect(screen.getByRole('list', { name: 'Legend' }).textContent).toBe('RecordedScheduled');
    });

    it('shows the issues instead of a picture when its input is broken', () => {
        render(<NetworkField input={{ ...network, edges: [{ from: 'a', to: 'z' }] }} title="Shape" description="Broken." />);

        expect(screen.getByRole('alert').textContent).toContain('VIZ_LINK_UNKNOWN_END');
        expect(document.querySelector('svg.viz-svg')).toBeNull();
    });

    it('selects a node by keyboard', () => {
        const onSelect = vi.fn();
        render(<NetworkField input={network} title="Shape" description="Two entries." onSelect={onSelect} />);

        fireEvent.keyDown(screen.getByRole('button', { name: 'validate customer' }), { key: 'Enter' });

        expect(onSelect).toHaveBeenCalledWith('a');
    });

    it('says when its motion is an illustration', () => {
        render(<NetworkField input={network} title="Shape" description="Two entries." motion={{ basis: 'conceptual', cues: [], length: 0 }} />);

        expect(screen.getByText('Illustration')).toBeTruthy();
    });
});

describe('ClusterField', () => {
    it('draws one selectable cluster per group with its count', () => {
        render(<ClusterField input={{ clusters: [{ id: 'failed', label: 'Failed', note: '2 runs', members: [{ id: 'r1', label: 'r1' }, { id: 'r2', label: 'r2' }] }] }} title="Runs" description="By status." onSelect={() => {}} />);

        expect(screen.getByRole('button', { name: 'Failed, 2 runs' })).toBeTruthy();
        expect(document.querySelectorAll('.viz-cluster-dot')).toHaveLength(2);
    });
});

describe('MatrixField', () => {
    it('says "Not evaluated" for a missing result, never "Pass"', () => {
        render(
            <MatrixField
                title="Behaviors"
                description="Across runs."
                input={{ rows: [{ id: 'r1', label: 'r1' }, { id: 'r2', label: 'r2' }], columns: [{ id: 'c', label: 'Welcome pack within 10 s' }], cells: { r1: { c: { outcome: 'fail', detail: 'Observed 20 s.' } } } }}
            />,
        );

        const rows = screen.getAllByRole('row');

        expect(rows[1]!.textContent).toContain('Fail');
        expect(rows[2]!.textContent).toContain('Not evaluated');
        expect(rows[2]!.textContent).not.toContain('Pass');
        expect(rows[3]!.textContent).toContain('1 fail, 1 not evaluated');
    });
});

describe('ReplayView', () => {
    const detail = completed as unknown as RunDetail;

    it('opens at the end and steps back one recorded moment at a time', () => {
        render(<ReplayView detail={detail} />);

        const slider = () => Number((screen.getByRole('slider', { name: 'Time in the run' }) as HTMLInputElement).value);
        const end = slider();

        fireEvent.click(screen.getByRole('button', { name: 'Previous recorded moment' }));

        expect(slider()).toBeLessThan(end);
        expect(screen.getByText('Recorded times, ×4')).toBeTruthy();
    });

    it('keeps its place when the speed changes', () => {
        render(<ReplayView detail={detail} />);

        const slider = () => Number((screen.getByRole('slider', { name: 'Time in the run' }) as HTMLInputElement).value);

        fireEvent.click(screen.getByRole('button', { name: 'Previous recorded moment' }));
        const before = slider();
        fireEvent.change(screen.getByRole('combobox'), { target: { value: '16' } });

        expect(slider()).toBe(before);
        expect(screen.getByText('Recorded times, ×16')).toBeTruthy();
    });

    it('can’t be played under reduced motion', () => {
        render(<ReplayView detail={detail} reducedMotion />);

        expect((screen.getByRole('button', { name: 'Play' }) as HTMLButtonElement).disabled).toBe(true);
    });
});

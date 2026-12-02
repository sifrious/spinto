import { readFileSync } from 'node:fs';
import { resolve } from 'node:path';
import { describe, expect, it } from 'vitest';
import * as visualization from './index';
import { implemented, views, viewsFor } from './registry';

const spec = readFileSync(resolve(__dirname, '../../../../SPEC.md'), 'utf8');

describe('registry', () => {
    it('gives every view its own id', () => {
        expect(new Set(views.map((view) => view.id)).size).toBe(views.length);
    });

    it('holds every implemented view to a component and projection that exist', () => {
        for (const view of implemented()) {
            if (view.component !== 'WorkflowGraph') expect(visualization, view.id).toHaveProperty(view.component);
            if (view.projection) expect(visualization, view.id).toHaveProperty(view.projection.split('.').pop()!);
        }
    });

    it('names only requirements SPEC.md has', () => {
        for (const view of views) {
            for (const requirement of view.requirements) expect(spec, `${view.id} names ${requirement}`).toMatch(new RegExp(`\\| ${requirement} \\|`));
        }
    });

    it('says what every deferred view waits for', () => {
        for (const view of views.filter((candidate) => candidate.status === 'deferred')) expect(view.waitsFor, view.id).toBeTruthy();
    });

    it('suggests views for an intent and a record', () => {
        expect(viewsFor('diagnose', 'RunSummary').map((view) => view.id)).toEqual(['runs.failureGroups']);
    });
});

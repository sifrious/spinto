# Visualizations

- [Introduction](#introduction)
- [Drawing a view](#drawing-a-view)
- [How a view says what it knows](#how-a-view-says-what-it-knows)
- [The views](#the-views)
- [Replaying a run](#replaying-a-run)
- [Motion](#motion)
- [When a view refuses to draw](#when-a-view-refuses-to-draw)
- [Exporting an image](#exporting-an-image)
- [The figures in these docs](#the-figures-in-these-docs)
- [Adding a view](#adding-a-view)
- [What the observer recorded](#what-the-observer-recorded)
- [Views that wait for records](#views-that-wait-for-records)
- [Testing](#testing)

<a name="introduction"></a>
## Introduction

Spinto draws runs as networks, timelines, clusters and matrices. Each view is a drawing of records Spinto has already read, such as a run's journal, its timeline or its check results. No view stores anything.

![A real run of customers.onboard drawn as a network: validation, two steps at once, an approval wait, a step that took three tries, a sleep, and the welcome email.](images/visualizations/onboarding-graph.svg)

The views live in `resources/js/components/visualization/`. They are SVG and HTML drawn by Spinto's own React components, with no charting or animation library:

```text
core/          evidence classes, outcomes, geometry, motion, validation (no React)
fields/        the components and their pure layouts
projections/   spinto.v1 records → a field's input (no React)
registry.ts    every view, what it reads, what it's for, what it must not be used for
export.ts      a drawn field → a standalone SVG file
```

The dashboard's pages don't use these views yet. The run page still draws its graph with `WorkflowGraph` in `resources/js/components/visualization/WorkflowGraph.tsx`.

<a name="drawing-a-view"></a>
## Drawing a view

A projection turns records into a field's input, and the field draws it. From a page in `resources/js/pages/Runs/`:

```tsx
import { NetworkField, runNetwork } from '../../components/visualization';

<NetworkField input={runNetwork(detail)} title={detail.run.workflow} description="Each entry in the order the run reached it." />;
```

`runNetwork` reads a `RunDetail` and places each entry at the column and lane the server's graph gave it. `NetworkField` draws the boxes and lines, a legend of the evidence classes on screen, and an ordered list of every mark for screen readers.

Every field takes the same props:

| Prop | What it does |
|------|--------------|
| `title`, `description` | The caption. Both are required, and both go into an exported image. |
| `selected`, `onSelect` | The selected mark's id, and a callback when a reader clicks a mark or presses Enter or Space on it. |
| `changed` | Ids whose records changed on the last refresh. They are emphasised once. |
| `motion`, `at` | A motion and the time to show it at. See [Motion](#motion). |
| `reducedMotion` | Shows the settled picture and ignores `motion`. |
| `dark` | Forces the dark palette. Without it, the field follows the page's `.dark` class. |

The same input always gives the same picture. Layouts don't use randomness or the clock, and a node that is already on screen keeps its place when a later one appears.

<a name="how-a-view-says-what-it-knows"></a>
## How a view says what it knows

Every mark carries an evidence class, and each class looks the same in every view:

| Class | Means | Drawn as |
|-------|-------|----------|
| Recorded | Read from a row the runtime wrote. | Solid |
| Observed | Spinto saw the native signal and kept it. | Solid |
| Derived | Computed from recorded rows when the page was read. | Solid |
| Scheduled | A time the runtime has set that hasn't happened yet. | Dashed, hollow |
| Not recorded | It happened, but no record of it was kept. | Dotted, hatched |
| Unknown | Spinto can't tell from what was recorded. | Sparse dots, hollow |
| Illustration | Drawn to explain how it works, not read from a run. | Solid, with an "Illustration" label on the figure |

`evidenceOfKnown()` in `core/evidence.ts` picks the class from a `Known<T>` value and its provenance source. A `notYet` value is scheduled only when the runtime has set a time for it.

Check results have their own outcomes, kept apart from run status: pass, fail, blocked, not run, not evaluated and unknown. A run with no result for a behavior shows as not evaluated, never as passing.

<a name="the-views"></a>
## The views

`registry.ts` lists every view. Each entry says which records it reads, what it's for, what it must not be used for, its evidence classes, motion, interactions, export formats and draw limit, and the SPEC.md requirements it serves.

| View | Field | Projection | Shows |
|------|-------|------------|-------|
| `run.graph` | `WorkflowGraph` | | The run page's graph. |
| `run.replay` | `ReplayView` | `frameAt` | A run as it stood at a chosen recorded moment. |
| `run.timeline` | `TimelineField` | `runTimeline` | Each entry from when it was reached to when it finished. |
| `workflow.shape` | `NetworkField` | `workflowShape` | The paths a set of runs took, with how many took each. |
| `run.diff` | `NetworkField` | `runDiff` | Two runs of one workflow, matched by entry id. |
| `runs.byStatus` | `ClusterField` | `statusClusters` | Runs gathered by their status now. |
| `runs.failureGroups` | `ClusterField` | `failureClusters` | Failed runs by workflow, entry and first error line. |
| `checks.matrix` | `MatrixField` | `checkMatrix` | Each run's result for each expected behavior. |
| `run.attempts` | `NetworkField` | `attemptNetwork` | A run's job attempts, the advances inside them and the step tries inside those. |
| `run.tries` | `TimelineField` | `tryTimeline` | Every observed step try, from its start to its end. |
| `workers.timeline` | `TimelineField` | `workerTimeline` | Workers from when they started to their last check-in. |

`viewsFor('diagnose', 'RunSummary')` returns the implemented views that suit an intent and read a record.

The run at the top of this page, as a timeline:

![The same run of customers.onboard, each entry from when it was reached to when it finished.](images/visualizations/onboarding-timeline.svg)

The observed shape is built from runs, not from a declared workflow definition, so it never shows a branch no run has taken. Runs that ended differently end at different nodes, and thicker lines are paths more runs took.

<a name="replaying-a-run"></a>
## Replaying a run

`ReplayView` shows a run's graph and timeline as they stood at a cursor:

```tsx
import { ReplayView } from '../../components/visualization';

<ReplayView detail={detail} reducedMotion={usePrefersReducedMotion()} />;
```

It opens at the end. The arrow buttons step between the times the store recorded: when the run was created, when each entry was reached and finished, and when a wait resumed. A scheduled time is never a stop. The slider scrubs, Play runs the replay at the chosen speed, and the speed is always on screen.

Entries the run hadn't reached at the cursor are drawn faint, and the timeline stops at the cursor. `frameAt(detail, at)` in `projections/replay.ts` computes each entry's state at a moment, so a test can check any frame without rendering.

The store keeps a step's try count and last error, not when each try ran, so a replay shows a step as running from its first reach to its finish. The [try timeline](#what-the-observer-recorded) shows each try's own times where the observer recorded them.

<a name="motion"></a>
## Motion

A motion is a list of cues: reveal, emphasise, trace and pulse, each on a mark id at a time. `sample(motion, at)` in `core/motion.ts` returns each mark's state at a time, so any frame can be drawn, tested or exported without playing the animation.

Every motion has a basis:

- **observed**: times come from the records, scaled by a stated speed. A replay is observed, and its caption says "Recorded times, ×4".
- **conceptual**: an illustration's choreography. The caption says "Illustration".

Under reduced motion, a field shows the final frame, a replay opens at the end and can't be played, and changed marks aren't emphasised. Nothing is hidden by motion: there is no cue that removes a mark.

`usePlayhead(length, { loop, reducedMotion })` drives `at` with `requestAnimationFrame`.

<a name="when-a-view-refuses-to-draw"></a>
## When a view refuses to draw

A field checks its input before it draws. If anything is wrong, it shows the problems in place of the picture:

| Code | Problem |
|------|---------|
| `VIZ_ID_DUPLICATE` | Two marks have the same id. |
| `VIZ_LINK_UNKNOWN_END` | A line starts or ends at a mark that isn't there. |
| `VIZ_GROUP_UNKNOWN_MEMBER` | A group names a member that isn't there. |
| `VIZ_LAYER_SKIP` | A layer link skips a layer. |
| `VIZ_LANE_UNKNOWN` | An interval names a lane that isn't there. |
| `VIZ_INTERVAL_BACKWARDS` | An interval ends before it starts. |
| `VIZ_CUE_UNKNOWN_TARGET` | A motion cue names a mark that isn't there. |
| `VIZ_OVER_LIMIT` | More marks than the view can draw legibly. Filter first. |

The limits are 120 network nodes, 600 runs per cluster, 80 layer members, 60 timeline lanes and 200 matrix rows. The cluster projections draw the newest runs past their limit and say how many they left out.

<a name="exporting-an-image"></a>
## Exporting an image

`standaloneSvg()` in `export.ts` wraps a drawn field as one SVG file. The file carries the field stylesheet, the dark palette for readers whose system is dark, the title and description, and its provenance: the view, the run or filter, and when the records were read.

```ts
import { renderToStaticMarkup } from 'react-dom/server';
import { standaloneSvg, svgOf } from '../../components/visualization';

const svg = standaloneSvg(svgOf(renderToStaticMarkup(field)), {
    title: 'customers.onboard, recorded times',
    description: 'Each entry from when it was reached to when it finished.',
    source: `run ${detail.run.id}`,
    readAt: detail.run.provenance.readAt,
    view: 'run.timeline@1',
});
```

In the browser, pass the field's `<svg class="viz-svg">` element's `outerHTML` instead. Click and keyboard attributes are removed from the file.

<a name="the-figures-in-these-docs"></a>
## The figures in these docs

The images in `docs/images/visualizations/` are drawn by the same fields. `figures.ts` defines them: illustrations are drawn by hand and marked as such, and the rest come from the serialized runs and observations in `tests/fixtures/` and the worker-interruption script's log.

![How Spinto reads a run.](images/visualizations/reader.svg)

![A worker killed mid-step, from the recovery script's log.](images/visualizations/recovery.svg)

The figures test fails when a committed image no longer matches its source. To write them again:

```shell
SPINTO_WRITE_FIGURES=1 npx vitest run resources/js/components/visualization/figures.test.tsx
```

<a name="adding-a-view"></a>
## Adding a view

1. Add an entry to `views` in `registry.ts`, with the records it reads, what to avoid, and the SPEC.md requirements it serves.
2. Write a projection in `projections/` that turns those records into an existing field's input. Keep it pure.
3. Test the projection against a serialized run in `tests/fixtures/`.
4. Add it to the gallery in `resources/js/test/preview/visualizations.tsx`.

Use an existing field if one fits. A new field needs a pure layout, validation with an issue code, a draw limit, a legend of the evidence classes it uses, and a screen-reader list in reading order.

<a name="what-the-observer-recorded"></a>
## What the observer recorded

Three views read the `Observation` and `WorkerSighting` records Spinto keeps, so they show what the runtime overwrites: every try of a step, the job attempt that ran it, and the workers.

![A worker killed mid-step: each job attempt, its advance and its step tries.](images/visualizations/attempts.svg)

`attemptNetwork(tree)` in `projections/observed.ts` reads an `AttemptTree`. The attempt whose worker was killed has no observed outcome, so it is drawn as unknown. The job attempt that ran the step again reports its try as attempt 1, because the cut-short try was never counted. Marks are named by their place in the tree, not by entry and attempt number, so the two tries stay apart.

![Every try of the same run, in time.](images/visualizations/tries.svg)

`tryTimeline(tree)` draws a bar for each try with an observed start and end. The cut-short try has no observed end, so it gets a marker where it started instead of a bar.

`workerTimeline(workers)` draws each worker from its start to its last check-in. A worker still checking in has its next check-in drawn as scheduled. One that missed it is marked not seen at the moment it was due. Job attempts aren't placed on workers, because the observations don't say which worker ran them.

<a name="views-that-wait-for-records"></a>
## Views that wait for records

A view that needs a record Spinto doesn't keep goes in the registry with `status: 'deferred'` and the record it waits for in `waitsFor`. None is deferred today.

Spinto doesn't draw declared workflow definitions, artifact lineage, or people and approvals outside the runtime, because it doesn't read them.

<a name="testing"></a>
## Testing

```shell
npx vitest run resources/js/components/visualization
```

The tests cover layout determinism, stable positions as records are added, motion sampled at timestamps and under reduced motion, every issue code, each projection against the serialized runs, the fields' accessible names and keyboard selection, the registry against SPEC.md, and the figures byte for byte.

To look at every view in light and dark:

```shell
npx vite --port 5199
open "http://localhost:5199/vendor/spinto/resources/js/test/preview/visualizations.html?theme=dark"
```

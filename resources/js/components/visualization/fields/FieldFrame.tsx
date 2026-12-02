import type { ReactNode } from 'react';
import { type EvidenceClass, evidenceEncodings, evidenceInUse } from '../core/evidence';
import type { MotionBasis } from '../core/motion';
import type { Issue } from '../core/validate';
import './fields.css';

export interface ReadingItem {
    id: string;
    label: string;
    evidence?: EvidenceClass;
}

export interface FieldFrameProps {
    /** Names the view for every reader; also the accessible name of the figure. */
    title: string;
    /** One sentence saying what the view shows and where its data came from. */
    description: string;
    /** When not empty, the view shows these instead of drawing anything. */
    issues: Issue[];
    /** Every mark in reading order, listed for screen readers in place of the drawing. */
    items: ReadingItem[];
    evidence?: EvidenceClass[];
    basis?: MotionBasis | null;
    speed?: number;
    dark?: boolean;
    kind: string;
    controls?: ReactNode;
    children: ReactNode;
}

/**
 * The frame every field sits in: a figure with a title, a description, the evidence legend, a note saying whether the
 * motion replays recorded times or illustrates, and an ordered list of the marks for screen readers. A field whose
 * input fails validation shows the issues here instead of a picture.
 */
export function FieldFrame({ title, description, issues, items, evidence = [], basis = null, speed, dark = false, kind, controls, children }: FieldFrameProps) {
    const legend = evidenceInUse(evidence);

    return (
        <figure className={`viz${dark ? ' viz-dark' : ''}`} data-viz={kind}>
            <figcaption className="viz-head">
                <span>
                    <span className="viz-title">{title}</span>
                    <span className="viz-description" style={{ display: 'block' }}>
                        {description}
                    </span>
                </span>
                {basis && <span className="viz-basis">{basisLabel(basis, speed)}</span>}
            </figcaption>
            {issues.length > 0 ? (
                <div className="viz-issues" role="alert">
                    <p style={{ margin: '0 0 6px', fontWeight: 600 }}>This view wasn’t drawn because its input has problems.</p>
                    <ul style={{ margin: 0, paddingLeft: 18 }}>
                        {issues.map((issue) => (
                            <li key={`${issue.code}:${issue.path}`}>
                                <code>{issue.code}</code> at <code>{issue.path}</code>: {issue.message}
                            </li>
                        ))}
                    </ul>
                </div>
            ) : (
                <>
                    <div className="viz-canvas">{children}</div>
                    <ol className="viz-sr" aria-label={`${title}, in reading order`}>
                        {items.map((item) => (
                            <li key={item.id}>
                                {item.label}
                                {item.evidence ? ` (${evidenceEncodings[item.evidence].label.toLowerCase()})` : ''}
                            </li>
                        ))}
                    </ol>
                    {controls}
                    {legend.length > 0 && (
                        <ul className="viz-legend" aria-label="Legend">
                            {legend.map((evidenceClass) => (
                                <li key={evidenceClass} title={evidenceEncodings[evidenceClass].meaning}>
                                    <svg width="28" height="10" aria-hidden="true">
                                        <line x1="1" y1="5" x2="27" y2="5" stroke="currentColor" strokeWidth="1.5" strokeDasharray={dashOf(evidenceClass)} />
                                    </svg>
                                    {evidenceEncodings[evidenceClass].label}
                                </li>
                            ))}
                        </ul>
                    )}
                </>
            )}
        </figure>
    );
}

export function basisLabel(basis: MotionBasis, speed?: number): string {
    if (basis === 'conceptual') return 'Illustration';

    return speed && speed !== 1 ? `Recorded times, ×${speed}` : 'Recorded times';
}

/** The dash pattern for a class, as an SVG attribute value, or undefined for solid lines. */
export function dashOf(evidence: EvidenceClass | undefined): string | undefined {
    const dash = evidence ? evidenceEncodings[evidence].dash : 'none';

    return dash === 'none' ? undefined : dash;
}

/** A diagonal hatch for things nobody recorded. One per drawing, under an id unique to it. */
export function HatchPattern({ id }: { id: string }) {
    return (
        <defs>
            <pattern id={id} width="6" height="6" patternUnits="userSpaceOnUse" patternTransform="rotate(45)">
                <line x1="0" y1="0" x2="0" y2="6" className="viz-gap" strokeWidth="1.5" />
            </pattern>
        </defs>
    );
}

/** An id that is safe inside `url(#…)`, from React's `useId`. */
export const safeId = (id: string) => `viz${id.replace(/[^a-zA-Z0-9_-]/g, '')}`;

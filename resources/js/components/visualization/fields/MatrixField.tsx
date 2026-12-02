import { memo } from 'react';
import { type CellOutcome, cellOutcomes, outcomeEncodings } from '../core/outcomes';
import { type Issue, duplicateIds, overLimit } from '../core/validate';
import { FieldFrame } from './FieldFrame';

export interface MatrixRow {
    id: string;
    label: string;
    href?: string;
}

export interface MatrixColumn {
    id: string;
    label: string;
}

export interface MatrixCell {
    outcome: CellOutcome;
    /** What the check expected and saw, or why there's no result. Shown as the cell's tooltip. */
    detail?: string;
}

export interface MatrixInput {
    rows: MatrixRow[];
    columns: MatrixColumn[];
    /** cells[row][column]. A missing cell is `notEvaluated`: there is no result, which is not the same as a pass. */
    cells: Record<string, Record<string, MatrixCell>>;
}

export const MATRIX_ROW_LIMIT = 200;

export function validateMatrix(input: MatrixInput): Issue[] {
    const rows = new Set(input.rows.map((row) => row.id));
    const columns = new Set(input.columns.map((column) => column.id));

    return [
        ...duplicateIds(input.rows, 'rows'),
        ...duplicateIds(input.columns, 'columns'),
        ...Object.entries(input.cells).flatMap(([row, cells]) => [
            ...(rows.has(row) ? [] : [{ code: 'VIZ_CELL_UNKNOWN_ROW', path: `cells.${row}`, message: `There is no row called ${row}.` }]),
            ...Object.keys(cells).flatMap((column) => (columns.has(column) ? [] : [{ code: 'VIZ_CELL_UNKNOWN_COLUMN', path: `cells.${row}.${column}`, message: `There is no column called ${column}.` }])),
        ]),
        ...overLimit(input.rows.length, MATRIX_ROW_LIMIT, 'rows', 'rows'),
    ];
}

export function cellOf(input: MatrixInput, row: string, column: string): MatrixCell {
    return input.cells[row]?.[column] ?? { outcome: 'notEvaluated' };
}

/** How many cells of each outcome a column holds, for the summary row. */
export function columnCounts(input: MatrixInput, column: string): Record<CellOutcome, number> {
    const counts = Object.fromEntries(cellOutcomes.map((outcome) => [outcome, 0])) as Record<CellOutcome, number>;

    for (const row of input.rows) counts[cellOf(input, row.id, column).outcome]++;

    return counts;
}

/**
 * A table of outcomes: rows are runs (or anything else with a stable id), columns are the behaviors checked against
 * them. Every outcome has its own word and shape as well as its colour, and an empty cell says "not evaluated" rather
 * than looking like a pass.
 */
export const MatrixField = memo(function MatrixField({ input, title, description, dark }: { input: MatrixInput; title: string; description: string; dark?: boolean }) {
    const issues = validateMatrix(input);

    return (
        <FieldFrame kind="matrix" title={title} description={description} issues={issues} items={[]} dark={dark}>
            <table className="viz-matrix">
                <caption className="viz-sr">{title}</caption>
                <thead>
                    <tr>
                        <th scope="col">Run</th>
                        {input.columns.map((column) => (
                            <th key={column.id} scope="col">
                                {column.label}
                            </th>
                        ))}
                    </tr>
                </thead>
                <tbody>
                    {input.rows.map((row) => (
                        <tr key={row.id} data-id={row.id}>
                            <th scope="row">{row.href ? <a href={row.href}>{row.label}</a> : row.label}</th>
                            {input.columns.map((column) => (
                                <td key={column.id}>
                                    <Cell cell={cellOf(input, row.id, column.id)} />
                                </td>
                            ))}
                        </tr>
                    ))}
                </tbody>
                <tfoot>
                    <tr>
                        <th scope="row">Totals</th>
                        {input.columns.map((column) => {
                            const counts = columnCounts(input, column.id);

                            return (
                                <td key={column.id}>
                                    {cellOutcomes
                                        .filter((outcome) => counts[outcome] > 0)
                                        .map((outcome) => `${counts[outcome]} ${outcomeEncodings[outcome].label.toLowerCase()}`)
                                        .join(', ')}
                                </td>
                            );
                        })}
                    </tr>
                </tfoot>
            </table>
        </FieldFrame>
    );
});

function Cell({ cell }: { cell: MatrixCell }) {
    const encoding = outcomeEncodings[cell.outcome];

    return (
        <span className={`viz-cell viz-tone-${encoding.tone}`} title={cell.detail ?? encoding.meaning}>
            <Glyph glyph={encoding.glyph} />
            {encoding.label}
        </span>
    );
}

function Glyph({ glyph }: { glyph: (typeof outcomeEncodings)[CellOutcome]['glyph'] }) {
    const common = { fill: 'none', stroke: 'currentColor', strokeWidth: 1.75, strokeLinecap: 'round' as const, strokeLinejoin: 'round' as const };

    return (
        <svg width="14" height="14" viewBox="0 0 14 14" aria-hidden="true">
            {glyph === 'check' && <path d="M3 7.5l2.5 2.5L11 4.5" {...common} />}
            {glyph === 'cross' && <path d="M4 4l6 6M10 4l-6 6" {...common} />}
            {glyph === 'bar' && <path d="M3.5 7h7" {...common} />}
            {glyph === 'ring' && <circle cx="7" cy="7" r="4" {...common} />}
            {glyph === 'dot' && <circle cx="7" cy="7" r="1.5" fill="currentColor" />}
            {glyph === 'query' && <path d="M5.2 5.2a1.9 1.9 0 113 1.5c-.7.4-1.2.8-1.2 1.6M7 10.6v.1" {...common} />}
        </svg>
    );
}

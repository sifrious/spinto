/**
 * Turns a redacted JSON value into rows for the payload tree. Values the policy replaced keep
 * their place, flagged, so the shape of the payload stays visible while its secrets don't.
 */

export type JsonType = 'object' | 'array' | 'string' | 'number' | 'boolean' | 'null';

export interface JsonNode {
    /** JSON pointer, `''` for the root, `/billing_token` for a key. */
    pointer: string;
    key: string | null;
    type: JsonType;
    /** The value as JSON text, for scalars. */
    text: string | null;
    redacted: boolean;
    children: JsonNode[];
}

export function typeOf(value: unknown): JsonType {
    if (value === null) return 'null';
    if (Array.isArray(value)) return 'array';
    if (typeof value === 'object') return 'object';
    if (typeof value === 'string') return 'string';
    if (typeof value === 'number') return 'number';
    if (typeof value === 'boolean') return 'boolean';

    return 'null';
}

/** Escapes one reference token of a JSON pointer (RFC 6901). */
export function escapeToken(token: string): string {
    return token.replace(/~/g, '~0').replace(/\//g, '~1');
}

export function buildTree(value: unknown, redactedPaths: string[], pointer = '', key: string | null = null): JsonNode {
    const redacted = new Set(redactedPaths);
    const type = typeOf(value);

    const node: JsonNode = {
        pointer,
        key,
        type,
        text: type === 'object' || type === 'array' ? null : JSON.stringify(value),
        redacted: redacted.has(pointer),
        children: [],
    };

    if (type === 'array') {
        node.children = (value as unknown[]).map((item, index) => buildTree(item, redactedPaths, `${pointer}/${index}`, String(index)));
    } else if (type === 'object') {
        node.children = Object.entries(value as Record<string, unknown>).map(([name, item]) =>
            buildTree(item, redactedPaths, `${pointer}/${escapeToken(name)}`, name),
        );
    }

    return node;
}

/** `{3 keys}`, `[2 items]`, `{}`. */
export function summary(node: JsonNode): string {
    const count = node.children.length;

    if (node.type === 'array') return count === 0 ? '[]' : `[${count} ${count === 1 ? 'item' : 'items'}]`;
    if (node.type === 'object') return count === 0 ? '{}' : `{${count} ${count === 1 ? 'key' : 'keys'}}`;

    return node.text ?? '';
}

/** Pointers of every container, for "expand all". */
export function containerPointers(node: JsonNode): string[] {
    if (node.type !== 'object' && node.type !== 'array') return [];

    return [node.pointer, ...node.children.flatMap(containerPointers)];
}

/** Containers to open at first: the root and its direct children, unless the payload is large. */
export function initiallyOpen(node: JsonNode, budget = 40): Set<string> {
    const open = new Set<string>([node.pointer]);
    let shown = node.children.length;

    for (const child of node.children) {
        if (child.children.length > 0 && shown + child.children.length <= budget) {
            open.add(child.pointer);
            shown += child.children.length;
        }
    }

    return open;
}

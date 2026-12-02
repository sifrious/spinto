/**
 * An absolute http(s) URL from configuration, such as a trace viewer's or Laravel Cloud's, or `null` for anything
 * else. A link the operator configured is still checked: no `javascript:` or relative URL becomes an `href`.
 */
export function externalHref(url: string): string | null {
    try {
        const { protocol } = new URL(url);

        // The URL as configured, so it reads as the operator wrote it.
        return protocol === 'https:' || protocol === 'http:' ? url.trim() : null;
    } catch {
        return null;
    }
}

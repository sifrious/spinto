/**
 * An absolute http(s) URL from configuration, such as a trace viewer's or Laravel Cloud's, or `null` for anything
 * else. A link the operator configured is still checked: no `javascript:` or relative URL becomes an `href`.
 */
export function externalHref(url: string): string | null {
    try {
        const parsed = new URL(url);

        return parsed.protocol === 'https:' || parsed.protocol === 'http:' ? parsed.href : null;
    } catch {
        return null;
    }
}

import { useSyncExternalStore } from 'react';

/** Light, dark, or `system`, which follows the operating system. */
export type Appearance = 'light' | 'dark' | 'system';

/** Where the choice is kept in this browser. The root view's inline script reads the same key before the first paint. */
export const APPEARANCE_KEY = 'spinto.appearance';

type State = { appearance: Appearance; resolvedAppearance: 'light' | 'dark' };

const serverState: State = { appearance: 'system', resolvedAppearance: 'light' };
const listeners = new Set<() => void>();
let state: State | undefined;

function stored(): Appearance {
    try {
        const value = localStorage.getItem(APPEARANCE_KEY);

        return value === 'light' || value === 'dark' ? value : 'system';
    } catch {
        return 'system';
    }
}

const media = () => window.matchMedia('(prefers-color-scheme: dark)');

/** Saves a choice and applies it to `<html>`: the `dark` class Tailwind's dark variant reads, and the colour scheme. */
export function setAppearance(appearance: Appearance) {
    const dark = appearance === 'dark' || (appearance === 'system' && media().matches);
    state = { appearance, resolvedAppearance: dark ? 'dark' : 'light' };

    document.documentElement.classList.toggle('dark', dark);
    document.documentElement.style.colorScheme = dark ? 'dark' : 'light';

    try {
        if (appearance === 'system') localStorage.removeItem(APPEARANCE_KEY);
        else localStorage.setItem(APPEARANCE_KEY, appearance);
    } catch {
        // Private windows may refuse storage; the choice still holds until the page closes.
    }

    listeners.forEach((listener) => listener());
}

const onSystemChange = () => setAppearance(state?.appearance ?? stored());

function subscribe(listener: () => void) {
    if (listeners.size === 0) {
        media().addEventListener('change', onSystemChange);
        setAppearance(stored());
    }
    listeners.add(listener);

    return () => {
        listeners.delete(listener);
        if (listeners.size === 0) media().removeEventListener('change', onSystemChange);
    };
}

/** The appearance choice, the theme it resolves to, and a setter that saves and applies a new one. */
export function useAppearance() {
    const { appearance, resolvedAppearance } = useSyncExternalStore(
        subscribe,
        () => state ?? serverState,
        () => serverState,
    );

    return { appearance, resolvedAppearance, setAppearance };
}

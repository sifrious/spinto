import { clsx, type ClassValue } from 'clsx';
import { twMerge } from 'tailwind-merge';

/** Joins class names, and lets a later Tailwind class win over an earlier one it conflicts with. */
export function cn(...classes: ClassValue[]): string {
    return twMerge(clsx(classes));
}

/** Whether a React child renders nothing. */
export function isEmpty(value: unknown): boolean {
    return value === undefined || value === null || value === false || value === '' || (Array.isArray(value) && value.every(isEmpty));
}

/** The colours Spinto's components draw with: zinc for neutral, sky, green, amber and red for the tones, indigo for the accent. */
export type Color = 'zinc' | 'sky' | 'green' | 'amber' | 'red' | 'indigo';

// A scheme such as https: or mailto:, or a protocol-relative //host.
const absolute = /^([a-z][a-z\d+\-.]*:|\/\/)/i;

/** Whether `href` stays inside this app, so Inertia can visit it without a full page load. */
export function isInApp(href: string): boolean {
    if (href.startsWith('#')) return false;
    if (!absolute.test(href)) return true;
    if (typeof window === 'undefined') return false;

    try {
        return new URL(href).origin === window.location.origin;
    } catch {
        return false;
    }
}

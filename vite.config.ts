import { mkdirSync, readdirSync, readFileSync, writeFileSync } from 'node:fs';
import { dirname, join, resolve } from 'node:path';
import tailwindcss from '@tailwindcss/vite';
import react from '@vitejs/plugin-react';
import type { Plugin } from 'vite';
import { defineConfig } from 'vitest/config';

/**
 * The colours Spinto renders: zinc for neutral, sky for info, green for success, amber for warning, red for danger,
 * and indigo, the accent. A Flux component given any other `color` renders unstyled.
 */
const palette = ['zinc', 'sky', 'green', 'amber', 'red', 'indigo'];

const otherColours = ['slate', 'gray', 'neutral', 'stone', 'orange', 'yellow', 'lime', 'emerald', 'teal', 'cyan', 'blue', 'violet', 'purple', 'fuchsia', 'pink', 'rose'].filter(
    (colour) => !palette.includes(colour),
);

// Spinto ships prebuilt: one script and one stylesheet, embedded in the crate and served by the
// host application at /vendor/spinto/. Host applications never need Node to install it.
export default defineConfig({
    base: '/vendor/spinto/',
    publicDir: false,
    plugins: [fluxClasses(), react(), tailwindcss()],
    resolve: {
        alias: { '@': resolve(import.meta.dirname, 'resources/js') },
    },
    build: {
        outDir: 'dist',
        emptyOutDir: false,
        cssCodeSplit: false,
        sourcemap: false,
        rolldownOptions: {
            input: 'resources/js/app.tsx',
            output: {
                entryFileNames: 'app.js',
                assetFileNames: (asset) => (asset.names?.[0]?.endsWith('.css') ? 'app.css' : '[name][extname]'),
                codeSplitting: false,
            },
        },
    },
    test: {
        environment: 'jsdom',
        include: ['resources/js/**/*.test.{ts,tsx}'],
        setupFiles: ['resources/js/test/setup.ts'],
    },
});

/**
 * Flux's stylesheet tells Tailwind to scan every Flux component (`@source "./"` in flux.css), so the build used to
 * compile every class of every component in every one of Flux's seventeen colours: 380 KB of CSS, most of it for
 * components and colours Spinto never renders.
 *
 * resources/css/app.css turns that scan off and reads the file this plugin writes instead: the class names in the Flux
 * modules Spinto imports, and in the Flux modules those import, minus the classes of colours outside Spinto's palette.
 * The file is rebuilt on every build, so importing another Flux component styles it without touching this list.
 */
function fluxClasses(): Plugin {
    const root = process.cwd();
    const dist = resolve(root, 'node_modules/@fluxui-dev/react/dist');
    const output = resolve(root, 'node_modules/.cache/spinto/flux-classes.txt');
    const unused = new RegExp(`(?:^|[^a-z])(?:${otherColours.join('|')})(?:[^a-z]|$)`);

    const write = () => {
        const exports = new Map<string, string>();

        for (const file of readdirSync(dist).filter((name) => name.endsWith('.js'))) {
            const source = readFileSync(join(dist, file), 'utf8');

            for (const match of source.matchAll(/export (?:function|const|class) (\w+)/g)) exports.set(match[1]!, join(dist, file));
        }

        // Flux icons are styled by heroicon.js; the provider and the Inertia entry render the toaster.
        const queue = [join(dist, 'heroicon.js'), join(dist, 'provider.js'), join(dist, 'inertia.js')];

        for (const file of sourceFiles(resolve(root, 'resources/js'))) {
            const source = readFileSync(file, 'utf8');

            for (const match of source.matchAll(/import\s*(?:type\s*)?\{([^}]*)\}\s*from\s*'@fluxui-dev\/react'/g)) {
                for (const name of match[1]!.split(',').map((part) => part.trim().split(/\s+as\s+/)[0]!.replace(/^type\s+/, ''))) {
                    const module = exports.get(name);

                    if (module) queue.push(module);
                }
            }
        }

        const seen = new Set<string>();
        const tokens = new Set<string>();

        while (queue.length > 0) {
            const file = queue.pop()!;

            if (seen.has(file)) continue;
            seen.add(file);

            let source: string;

            try {
                source = readFileSync(file, 'utf8');
            } catch {
                continue;
            }

            for (const match of source.matchAll(/from '(\.\.?\/[^']+\.js)'/g)) queue.push(resolve(dirname(file), match[1]!));

            for (const token of source.split(/[\s'"`]+/)) {
                if (token !== '' && !unused.test(token)) tokens.add(token);
            }
        }

        mkdirSync(dirname(output), { recursive: true });
        writeFileSync(output, [...tokens].join('\n'));
    };

    return {
        name: 'spinto:flux-classes',
        buildStart: write,
        configureServer: write,
    };
}

function sourceFiles(directory: string): string[] {
    return readdirSync(directory, { withFileTypes: true }).flatMap((entry) => {
        const path = join(directory, entry.name);

        if (entry.isDirectory()) return sourceFiles(path);

        return /\.tsx?$/.test(entry.name) && !/\.test\.tsx?$/.test(entry.name) ? [path] : [];
    });
}

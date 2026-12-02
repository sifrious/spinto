import tailwindcss from '@tailwindcss/vite';
import react from '@vitejs/plugin-react';
import { defineConfig } from 'vitest/config';

// Spinto ships prebuilt: one script and one stylesheet, embedded in the crate and served by the
// host application at /vendor/spinto/. Host applications never need Node to install it.
export default defineConfig({
    base: '/vendor/spinto/',
    publicDir: false,
    plugins: [react(), tailwindcss()],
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

// Finishes dist/THIRD-PARTY-NOTICES.md. Vite writes the license of every package bundled into app.js, but app.css
// also holds Tailwind CSS's own rules, which Vite doesn't count as a bundled package.
import { readFileSync, writeFileSync } from 'node:fs';

const file = 'dist/THIRD-PARTY-NOTICES.md';
const bundled = readFileSync(file, 'utf8').replace(/^# Licenses\n\nThe app bundles.*\n/, '# Third-party notices\n\nSpinto’s built frontend, `dist/app.js` and `dist/app.css`, includes code from these packages.\n');
if (bundled.includes('\n## tailwindcss - ')) process.exit();
const { version, license } = JSON.parse(readFileSync('node_modules/tailwindcss/package.json', 'utf8'));
const missing = [...bundled.matchAll(/^## (.+)\n+(?=## |$(?![\s\S]))/gm)].map(([, name]) => name);

if (!bundled.startsWith('# Third-party notices') || missing.length > 0) {
    throw new Error(`${file} isn't what Vite usually writes${missing.length > 0 ? `: no license text for ${missing.join(', ')}` : ''}`);
}

writeFileSync(file, `${bundled.trimEnd()}\n\n## tailwindcss - ${version} (${license})\n\n${readFileSync('node_modules/tailwindcss/LICENSE', 'utf8').trim()}\n`);

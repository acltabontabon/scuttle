import { defineConfig } from 'vite';

// `base` stays relative so one build works wherever it is served from: at the
// root of https://scuttle.aclt.dev, under /scuttle/ where GitHub Pages puts a
// project without a domain of its own, and on localhost.
export default defineConfig({
  base: './',
  build: {
    outDir: 'dist',
    emptyOutDir: true,
    assetsInlineLimit: 2048,
  },
  server: { port: 5280 },
  preview: { port: 4173 },
});

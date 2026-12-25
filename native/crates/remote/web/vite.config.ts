import { defineConfig } from 'vite'

// The page is served under /dawsha/, so its files are named from where the page is.
export default defineConfig({
  base: './',
  build: { outDir: 'dist', emptyOutDir: true, minify: false, rollupOptions: { input: 'remote.html' } }
})

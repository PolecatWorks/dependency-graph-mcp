import { defineConfig } from 'vite';
import { svelte } from '@sveltejs/vite-plugin-svelte';

const apiTarget = process.env.API_TARGET ?? 'http://127.0.0.1:8080';

const proxyConfig = {
  '/api': {
    target: apiTarget,
    changeOrigin: true,
  },
  '/snapshot': {
    target: apiTarget,
    changeOrigin: true,
  },
};

export default defineConfig({
  plugins: [svelte()],
  server: {
    port: 5173,
    strictPort: false,
    proxy: proxyConfig,
  },
  preview: {
    port: 5173,
    strictPort: false,
    proxy: proxyConfig,
  },
});

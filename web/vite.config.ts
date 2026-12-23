import adapter from '@sveltejs/adapter-static'
import { sveltekit } from '@sveltejs/kit/vite'
import { defineConfig } from 'vite'

export default defineConfig({
  plugins: [
    sveltekit({
      adapter: adapter({
        fallback: 'index.html',
      }),
    }),
  ],
  envPrefix: ['VITE_', 'PUBLIC_'],
  server: {
    port: 4321,
    strictPort: true,
    host: '0.0.0.0',
    allowedHosts: ['dev.ts.jlai.ca'],
  },
  preview: {
    port: 4321,
    strictPort: true,
    host: '0.0.0.0',
  },
})

import { defineConfig } from 'vite'
import { tanstackStart } from '@tanstack/react-start/plugin/vite'
import tailwindcss from '@tailwindcss/vite'
import viteReact from '@vitejs/plugin-react'

export default defineConfig({
  server: {
    port: 3000,
    strictPort: true,
  },
  resolve: {
    tsconfigPaths: true,
  },
  plugins: [
    tailwindcss(),
    tanstackStart({
      spa: {
        enabled: true,
        // Tauri serves static files by path, so the shell must be index.html.
        prerender: { outputPath: '/index.html' },
      },
    }),
    // React's Vite plugin must come after Start's plugin.
    viteReact(),
  ],
  clearScreen: false,
})

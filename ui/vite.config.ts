import react from '@vitejs/plugin-react'
import { defineConfig } from 'vite'

// Em desenvolvimento, a UI fala com o daemon pelo proxy (mesma origem, sem CORS).
export default defineConfig({
  plugins: [react()],
  server: {
    proxy: {
      '/api': {
        target: `http://127.0.0.1:${process.env.AIDLE_PORT ?? '7433'}`,
        rewrite: (path) => path.replace(/^\/api/, ''),
      },
    },
  },
})

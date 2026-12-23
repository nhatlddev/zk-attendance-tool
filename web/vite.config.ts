import { defineConfig } from 'vite';
import react from '@vitejs/plugin-react';
export default defineConfig({
  plugins: [react()],
  build: {
    outDir: '../crates/zk-api/assets/web', emptyOutDir: true, chunkSizeWarningLimit: 1600,
    // Stable (unhashed) filenames: rebuilds overwrite the same files
    // instead of creating/deleting hashed ones (keeps git history
    // clean). Cache freshness is handled server-side with ETag +
    // Cache-Control: no-cache revalidation in zk-api.
    rollupOptions: { output: {
      entryFileNames: 'assets/[name].js',
      chunkFileNames: 'assets/[name].js',
      assetFileNames: 'assets/[name][extname]',
    } },
  },
  server: { proxy: { '/api': 'http://127.0.0.1:8787', '/health': 'http://127.0.0.1:8787', '/openapi.json': 'http://127.0.0.1:8787' } },
});

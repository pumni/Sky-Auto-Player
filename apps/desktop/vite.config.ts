import babel from '@rolldown/plugin-babel';
import tailwindcss from '@tailwindcss/vite';
import react, { reactCompilerPreset } from '@vitejs/plugin-react';
import { defineConfig } from 'vite';
import tauriConfig from './src-tauri/tauri.conf.json' with { type: 'json' };

const devUrl = new URL(tauriConfig.build.devUrl);

export default defineConfig({
  plugins: [tailwindcss(), react(), babel({ presets: [reactCompilerPreset()] })],
  resolve: {
    tsconfigPaths: true,
  },
  server: { host: devUrl.hostname, port: Number(devUrl.port), strictPort: true },
  clearScreen: false,
});

// @ts-check
import { loadEnv } from 'vite';
import { defineConfig } from 'astro/config';
import sitemap from '@astrojs/sitemap';
import svelte from '@astrojs/svelte';

const { PAGES_BASE_URL } = loadEnv('production', '.', 'PAGES_');
const deployment = new URL(PAGES_BASE_URL || 'https://glassboard.dev');
export default defineConfig({
  site: deployment.origin,
  base: deployment.pathname,
  trailingSlash: 'always',
  // The installation page is gone, but older links to it are still around.
  redirects: { '/install': `${deployment.pathname.replace(/\/?$/, '/')}#download` },
  integrations: [sitemap(), svelte()],
  // Astro's dev toolbar docks at the bottom center, on top of the Glassboard toolbar.
  devToolbar: { enabled: false },
  // The toolbar picture is rendered at build time, and its icons ship as .svelte files Node can't load itself.
  vite: { resolve: { noExternal: ['@lucide/svelte'] } },
});

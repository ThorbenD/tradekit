// SPDX-License-Identifier: AGPL-3.0-only
// Tradoor Terminal © 2026 rsalianto, https://github.com/tradoor-terminal/tradoor (terms: LICENSING.md)

const assets = '/brand';

export const brand = {
  name: 'TradeKit',
  shortName: 'TradeKit',
  title: 'TradeKit — open-source order flow trading terminal',
  themeColor: '#0b1322',
  mint: '#2ce4b5',
  logo: `${assets}/logo-dark.svg`,
  logoLight: `${assets}/logo-light.svg`,
  markMotion: `${assets}/mark-motion.svg`,
  wordmark: `${assets}/wordmark-dark.svg`,
  wordmarkLight: `${assets}/wordmark-light.svg`,
  favicon: `${assets}/favicon.svg`,
  appleTouchIcon: `${assets}/apple-touch-icon.png`,
  preview: `${assets}/share.png`,
  manifest: '/site.webmanifest',
  icons: [
    { src: `${assets}/icon-192.png`, sizes: '192x192', type: 'image/png' },
    { src: `${assets}/icon-512.png`, sizes: '512x512', type: 'image/png' },
    { src: `${assets}/icon-maskable-512.png`, sizes: '512x512', type: 'image/png', purpose: 'maskable' },
    { src: `${assets}/favicon.svg`, sizes: 'any', type: 'image/svg+xml' },
  ],
} as const;

/** Keep upstream translation keys so catalog updates can merge as-is. */
export function brandCopy(text: string): string {
  return text.replace(/(?<![\w/.:@-])tradoor(?: terminal)?(?![\w:/@-]|\.[\w])/gi, brand.name);
}

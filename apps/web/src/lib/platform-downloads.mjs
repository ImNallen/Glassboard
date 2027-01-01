// @ts-check

/** @typedef {'macos' | 'windows' | 'linux' | null} DesktopPlatform */
/** @typedef {{ userAgent?: string, platform?: string, maxTouchPoints?: number, userAgentData?: { platform?: string, mobile?: boolean } }} PlatformHints */

/** @type {{ platform: Exclude<DesktopPlatform, null>, hint: RegExp, identity: RegExp }[]} */
const platforms = [
  { platform: 'macos', hint: /^macOS$/i, identity: /Macintosh|MacIntel|MacPPC|Mac68K/i },
  { platform: 'windows', hint: /^Windows$/i, identity: /Windows|Win32|Win64/i },
  { platform: 'linux', hint: /^Linux$/i, identity: /Linux/i },
];

/** @param {PlatformHints} hints @returns {DesktopPlatform} */
export function detectDesktopPlatform(hints) {
  const identity = `${hints.userAgent ?? ''} ${hints.platform ?? ''}`;
  if (hints.userAgentData?.mobile || /Android|iPhone|iPad|iPod|Mobile|CrOS|ChromeOS/i.test(identity)) return null;
  if (/Macintosh|MacIntel|MacPPC|Mac68K/i.test(identity) && (hints.maxTouchPoints ?? 0) > 1) return null;

  const hint = hints.userAgentData?.platform?.trim();
  const match = platforms.find(entry => hint ? entry.hint.test(hint) : entry.identity.test(identity));
  return match?.platform ?? null;
}

/** @type {Record<Exclude<DesktopPlatform, null>, string>} */
const names = { macos: 'macOS', windows: 'Windows', linux: 'Linux' };

/**
 * What the main download button says to a visitor on `platform`, or null when there is no installer for it.
 * @param {DesktopPlatform} platform @param {string[]} available Platforms with an installer in this release.
 */
export function recommendDownload(platform, available) {
  if (!platform || !available.includes(platform)) return null;
  const others = platforms.map(entry => entry.platform).filter(other => other !== platform && available.includes(other)).map(other => names[other]);
  const limits = platform === 'linux' ? ' Linux support is experimental and needs an X11 session.' : '';
  return { label: `Download for ${names[platform]}`, note: `Free and open source.${limits}${others.length ? ` Also for ${others.join(' and ')}.` : ''}` };
}

/** Point the main button straight at the installer for this computer. @param {Document} document @param {PlatformHints} hints */
export function enhancePlatformDownloads(document, hints) {
  const button = document.querySelector('[data-download]'), note = document.querySelector('[data-download-note]');
  const links = [...document.querySelectorAll('[data-platform]')].flatMap(link => link instanceof HTMLAnchorElement ? [link] : []);
  const platform = detectDesktopPlatform(hints);
  const choice = recommendDownload(platform, links.map(link => link.dataset.platform ?? ''));
  const link = links.find(link => link.dataset.platform === platform);
  if (!choice || !link || !(button instanceof HTMLAnchorElement) || !note) return;
  button.href = link.href;
  button.textContent = choice.label;
  note.textContent = choice.note;
}

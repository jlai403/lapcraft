import { latestFor } from './releases'

export interface Download {
  id: 'android' | 'macos' | 'linux'
  platform: string
  version: string
  requirement: string
  detail: string
  href: string
  action: string
}

const RELEASES = 'https://github.com/jlai403/lapcraft/releases/latest/download'

export const downloads: Download[] = [
  {
    id: 'android',
    platform: 'Android',
    version: latestFor('android').version,
    requirement: 'Android 10 or later',
    detail: 'APK from GitHub.',
    href: `${RELEASES}/LapCraft.apk`,
    action: 'Download APK',
  },
  {
    id: 'macos',
    platform: 'macOS',
    version: latestFor('desktop').version,
    requirement: 'macOS 13 or later, Apple Silicon',
    detail: 'DMG. The build is not notarized. The first launch asks for Open Anyway in System Settings, Privacy and Security.',
    href: `${RELEASES}/LapCraft.dmg`,
    action: 'Download DMG',
  },
  {
    id: 'linux',
    platform: 'Linux',
    version: latestFor('desktop').version,
    requirement: 'x86_64, Ubuntu 24.04 or later, Debian 13 or later, Fedora or Arch',
    detail: 'AppImage. Make it executable and run it. It updates itself.',
    href: `${RELEASES}/LapCraft-x86_64.AppImage`,
    action: 'Download AppImage',
  },
]

export function downloadFor(id: Download['id']): Download {
  const match = downloads.find((download) => download.id === id)
  if (!match) throw new Error(`downloads: no ${id} entry`)
  return match
}

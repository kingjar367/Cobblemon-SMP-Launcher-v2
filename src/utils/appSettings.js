/**
 * Cobblemon SMP — Minecraft Launcher
 * Created by FoxStudio. AI-assisted development.
 *
 * Based on FoxStudio's MIT-licensed launcher; see LICENSE.

 *
 * NOTICE:
 *   - This software is provided as-is without warranty of any kind.

 *   - If you use or reference this code, please credit FoxStudio.
 *   - Minecraft is a trademark of Mojang Studios / Microsoft. This project is not affiliated with Mojang.
 */















 
















import { isTauri, tauriInvoke } from './desktopBridge'

const isElectron = typeof window !== 'undefined' && window.electronAPI

const LOCAL_STORAGE_KEY = 'cobblemon_smp_settings'

export const DEFAULT_SETTINGS = {
  autoCheckUpdate:      true,
  hideLauncherOnLaunch: true,
  showLogWindow:        true,
  dataSyncEnabled:      true,
  discordRPC:           false,
  starTrail:            true,
  boostMode:            false,
  bigCoreMode:          false,
  borderRadius:         12,
  borderColor:          'rgba(255,255,255,0.08)',
  theme:                'default',
  agreedTos:            false,
  agreedPrivacy:        false,
  language:             'vi',
  initialSetupCompleted: false,
}

const SETTING_KEYS = Object.keys(DEFAULT_SETTINGS)

function hasOwn(obj, key) {
  return !!obj && Object.prototype.hasOwnProperty.call(obj, key)
}

export function sanitizeSettings(input = {}) {
  const safe = { ...DEFAULT_SETTINGS }
  if (!input || typeof input !== 'object') return safe

  for (const key of SETTING_KEYS) {
    if (key in input) safe[key] = input[key]
  }

  return safe
}

function readLocalSettingsRaw() {
  if (typeof window === 'undefined') return {}

  try {
    const raw = localStorage.getItem(LOCAL_STORAGE_KEY)
    return raw ? JSON.parse(raw) : {}
  } catch {
    return {}
  }
}

function writeLocalSettings(settings) {
  if (typeof window === 'undefined') return

  try {
    localStorage.setItem(LOCAL_STORAGE_KEY, JSON.stringify(sanitizeSettings(settings)))
  } catch {
    return
  }
}

function mergeStoredSettings(primary = {}, fallback = {}) {
  const merged = {}

  for (const key of SETTING_KEYS) {
    if (hasOwn(primary, key)) merged[key] = primary[key]
    else if (hasOwn(fallback, key)) merged[key] = fallback[key]
  }

  return sanitizeSettings(merged)
}

export async function loadAppSettings() {
  const local = readLocalSettingsRaw()

  if (isElectron) {
    try {
      const remote = await window.electronAPI.getSettings()
      return mergeStoredSettings(remote, local)
    } catch {
      return sanitizeSettings(local)
    }
  }

  if (isTauri) {
    try {
      const remote = await tauriInvoke('get_settings')
      return mergeStoredSettings(remote, local)
    } catch {
      return mergeStoredSettings(local, {})
    }
  }

  return sanitizeSettings(local)
}

export async function isInitialSetupRequired() {
  if (isElectron) {
    try { return await window.electronAPI.isInitialSetupRequired() } catch { return false }
  }

  if (isTauri) {
    try { return await tauriInvoke('is_initial_setup_required') } catch { return false }
  }

  return readLocalSettingsRaw().initialSetupCompleted !== true
}

export async function saveAppSettings(settings) {
  const safe = sanitizeSettings(settings)

  writeLocalSettings(safe)

  if (isElectron) {
    try { await window.electronAPI.saveSettings(safe) } catch {
      return safe
    }
  }

  if (isTauri) {
    try { await tauriInvoke('save_settings', { patch: safe }) } catch {
      return safe
    }
  }

  if (typeof window !== 'undefined') {
    window.dispatchEvent(new CustomEvent('cobblemon-settings-changed', { detail: safe }))
  }

  return safe
}

export function applyAppSettings(settings) {
  if (typeof window === 'undefined') return

  const safe = sanitizeSettings(settings)

  if (safe.borderRadius !== undefined) {
    document.documentElement.style.setProperty('--app-radius', `${safe.borderRadius}px`)
  }
  if (safe.borderColor) {
    document.documentElement.style.setProperty('--app-border-color', safe.borderColor)
  }

  const theme = safe.theme || 'default'
  document.documentElement.setAttribute('data-theme', theme)
}
194

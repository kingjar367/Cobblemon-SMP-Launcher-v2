import { invoke } from '@tauri-apps/api/core'
import { listen } from '@tauri-apps/api/event'
import { openUrl } from '@tauri-apps/plugin-opener'

export const isTauri = typeof window !== 'undefined'
  && typeof window.__TAURI_INTERNALS__?.invoke === 'function'

export function tauriInvoke(command, args) {
  if (!isTauri) return Promise.reject(new Error('Tauri runtime không khả dụng'))
  return invoke(command, args)
}

export async function tauriListen(event, handler) {
  if (!isTauri) return () => {}
  return listen(event, ({ payload }) => handler(payload))
}

export function openExternal(url) {
  if (isTauri) return openUrl(url)
  if (typeof window !== 'undefined' && window.electronAPI?.openExternal) {
    return window.electronAPI.openExternal(url)
  }
  return Promise.reject(new Error('Không có dịch vụ mở liên kết ngoài'))
}

// Native preparation pipeline for the fixed Cobblemon SMP Fabric profile.
export async function prepareTauriMinecraftClient(gameVersion, loaderVersion) {
  const version = await tauriInvoke('resolve_minecraft_version', { gameVersion })
  const java = await tauriInvoke('ensure_java_runtime', { gameVersion })
  const resources = await tauriInvoke('install_minecraft_resources', { gameVersion })
  const fabric = await tauriInvoke('install_fabric_loader', { gameVersion, loaderVersion })
  return { version, java, resources, fabric }
}

export async function launchTauriMinecraft(options) {
  const { gameVersion, loaderVersion, username, uuid, ramMb, serverAddress, instancePath } = options
  const prepared = await prepareTauriMinecraftClient(gameVersion, loaderVersion)
  const launch = await tauriInvoke('build_minecraft_launch_arguments', {
    request: {
      gameVersion,
      username,
      uuid,
      ramMb,
      serverAddress,
      instancePath,
      javaPath: prepared.java.javaPath,
      fabricMainClass: prepared.fabric.mainClass,
      fabricLibraries: prepared.fabric.libraries,
    },
  })
  const pid = await tauriInvoke('start_java_process', {
    javaPath: launch.javaPath,
    args: launch.args,
    workingDir: launch.workingDir,
  })
  return { pid, launch, prepared }
}

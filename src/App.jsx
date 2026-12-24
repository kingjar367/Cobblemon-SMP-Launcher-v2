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















 
















import { useState, useEffect, useRef, useCallback, lazy, Suspense } from 'react'
import TitleBar from './components/TitleBar'
import CloseModal from './components/CloseModal'
import HomePage from './components/HomePage'
import InitialSetup from './components/InitialSetup'
import CursorTrail from './components/CursorTrail'
import TooltipProvider from './components/ui/TooltipProvider'
import UpdateModal from './components/UpdateModal'
import { AccountsProvider } from './hooks/useAccounts'
import { loadAppSettings, applyAppSettings, isInitialSetupRequired } from './utils/appSettings'
import { isTauri, tauriInvoke, tauriListen, launchTauriMinecraft } from './utils/desktopBridge'
import { LangProvider } from './i18n/LangProvider'

const SettingsPage = lazy(() => import('./components/settings/SettingsPage'))
const CrashAnalyzerModal = lazy(() => import('./components/crash/CrashAnalyzerModal'))

const isElectron = typeof window !== 'undefined' && window.electronAPI

function AppInner() {
  const [settingsOpen, setSettingsOpen] = useState(false)
  const [logPanelOpen, setLogPanelOpen] = useState(false)
  const [showCloseModal, setShowCloseModal] = useState(false)

  const [instances, setInstances] = useState(new Map())
  
  const instancesRef = useRef(new Map())

  const [launchState, setLaunchState] = useState('idle')
  const [progress, setProgress]       = useState(null)
  const [launchError, setLaunchError] = useState(null)
  const [activeKey, setActiveKey]     = useState(null)
  const [crashData, setCrashData]     = useState(null)

  const cleanupRef = useRef([])

  const updateInstance = useCallback((key, patch) => {
    setInstances(prev => {
      const next = new Map(prev)
      const cur  = next.get(key) || {}
      const updated = { ...cur, ...patch }
      next.set(key, updated)
      instancesRef.current = next
      return next
    })
  }, [])

  useEffect(() => {
    if (isTauri) {
      let disposed = false
      let unlisteners = []
      Promise.all([
        tauriListen('launcher:progress', data => {
          setProgress(data)
          setActiveKey(currentKey => {
            if (!currentKey) return currentKey
            setInstances(prev => {
              const next = new Map(prev)
              const current = next.get(currentKey)
              if (current) {
                const logs = data.log ? [...(current.logs || []).slice(-1999), `[Launcher] ${data.log}`] : current.logs
                next.set(currentKey, { ...current, progress: data, state: data.phase === 'error' ? 'error' : 'downloading', logs })
              }
              instancesRef.current = next
              return next
            })
            return currentKey
          })
          if (data.phase === 'error') {
            setLaunchState('error')
            setLaunchError(data.error || data.log || 'Lỗi trong quá trình chuẩn bị Minecraft')
          }
        }),
        tauriListen('game-log', line => {
          const text = typeof line === 'string' ? line : String(line?.line || '')
          if (!text) return
          setActiveKey(currentKey => {
            if (!currentKey) return currentKey
            setInstances(prev => {
              const next = new Map(prev)
              const current = next.get(currentKey)
              if (current) {
                const logs = [...(current.logs || []).slice(-1999), text]
                const launcherLogs = text.startsWith('[Launcher]')
                  ? [...(current.launcherLogs || []).slice(-1999), text]
                  : current.launcherLogs
                next.set(currentKey, { ...current, logs, launcherLogs })
              }
              instancesRef.current = next
              return next
            })
            return currentKey
          })
        }),
        tauriListen('game-exited', result => {
          const code = typeof result === 'number' ? result : Number(result?.code ?? -1)
          const active = [...instancesRef.current.entries()].find(([, item]) =>
            (item.state === 'running' || item.state === 'downloading')
            && (!result?.pid || !item.pid || item.pid === result.pid)
          )
          if (active) {
            const [key, item] = active
            setInstances(prev => {
              const next = new Map(prev)
              const current = next.get(key)
              if (current) next.set(key, { ...current, state: 'stopped', exitCode: code })
              instancesRef.current = next
              return next
            })
            if (code !== 0) {
              setCrashData({
                logs: result?.logs?.length ? result.logs : (item.logs || []),
                profileId: item.profileId,
                accountId: item.accountId || null,
                instancePath: item.instancePath || null,
                gameVersion: item.gameVersion || null,
                loader: item.loader || null,
                profileName: item.profileName || '',
                exitCode: code,
                logPath: result?.logPath || null,
              })
              setLaunchError(`Minecraft đã thoát với mã lỗi ${code}${result?.logPath ? ` · Log: ${result.logPath}` : ''}`)
            }
            setTimeout(() => setInstances(prev => {
              const next = new Map(prev)
              next.delete(key)
              instancesRef.current = next
              return next
            }), 3000)
          }
          setLaunchState('idle')
          setProgress(null)
          setActiveKey(null)
        }),
      ]).then(unsubs => {
        if (disposed) unsubs.forEach(unsub => unsub?.())
        else unlisteners = unsubs
      }).catch(error => {
        console.error('[Tauri events] Không đăng ký được event:', error)
      })
      return () => {
        disposed = true
        unlisteners.forEach(unsub => unsub?.())
      }
    }

    if (!isElectron) return

    cleanupRef.current.forEach(fn => fn?.())
    cleanupRef.current = []

    const unsubProgress = window.electronAPI.onLaunchProgress((data) => {
      setProgress(data)
      if (data.phase === 'running') {
        setLaunchState('running')
        
        window.electronAPI.lanStartScan?.().catch?.(() => {})
      }
      if (data.phase === 'error') {
        setLaunchState('error')
        setLaunchError(data.error || data.log)
      }

      setActiveKey(currentKey => {
        if (currentKey) {
          setInstances(prev => {
            const next = new Map(prev)
            const cur  = next.get(currentKey)
            if (cur) {
              const newState = data.phase === 'error'   ? 'error'       :
                               data.phase === 'running'  ? 'running'     : 'downloading'

              const extraLog = (data.phase === 'error' && (data.error || data.log))
                ? [`[ERR] ${data.error || data.log}`]
                : []
              next.set(currentKey, {
                ...cur,
                progress: data,
                state: newState,
                logs: extraLog.length > 0
                  ? [...(cur.logs || []).slice(-499), ...extraLog]
                  : cur.logs,
              })
            }
            instancesRef.current = next
            return next
          })
        }
        return currentKey
      })
    })

    const unsubLog = window.electronAPI.onLaunchLog((data) => {
      setActiveKey(currentKey => {
        if (currentKey) {
          setInstances(prev => {
            const next = new Map(prev)
            const cur  = next.get(currentKey)
            if (cur) {
              const newLog = data.line
              const newLogs = [...(cur.logs || []).slice(-1999), newLog]
              const newLauncherLogs = newLog.startsWith('[Launcher]')
                ? [...(cur.launcherLogs || []).slice(-1999), newLog]
                : (cur.launcherLogs || [])
              next.set(currentKey, { ...cur, logs: newLogs, launcherLogs: newLauncherLogs })
            }
            instancesRef.current = next
            return next
          })
        }
        return currentKey
      })
    })

    const unsubLogUpdate = window.electronAPI.onLaunchLogUpdate?.((data) => {
      setActiveKey(currentKey => {
        if (currentKey) {
          setInstances(prev => {
            const next = new Map(prev)
            const cur  = next.get(currentKey)
            if (cur) {
              const logs = cur.logs || []
              const updated = logs.length > 0
                ? [...logs.slice(0, -1), data.line]
                : [data.line]
              next.set(currentKey, { ...cur, logs: updated })
            }
            instancesRef.current = next
            return next
          })
        }
        return currentKey
      })
    })

    const unsubStop = window.electronAPI.onGameStopped((data) => {
      const realKey = data?.profileId && data?.accountId
        ? `${data.profileId}::${data.accountId}`
        : null

      
      window.electronAPI.lanStopScan?.().catch?.(() => {})

      
      
      const exitCode = data?.code ?? 0
      if (exitCode !== 0 && isElectron) {
        const currentInstances = instancesRef.current

        
        let inst = realKey ? currentInstances.get(realKey) : null
        if (!inst && data?.profileId) {
          inst = currentInstances.get(`${data.profileId}::`)
        }
        if (!inst && data?.profileId) {
          
          inst = [...currentInstances.values()].find(i => i.profileId === data.profileId)
        }

        const logs = inst?.logs || []

        
        window.electronAPI.getProfiles().then(profilesData => {
          const profile = profilesData?.profiles?.find(p => p.id === data.profileId)
          setCrashData({
            logs,
            profileId: data.profileId,
            accountId: data.accountId || null,
            instancePath: profile?.instancePath || null,
            gameVersion: profile?.gameVersion || null,
            loader: profile?.loader || null,
            profileName: inst?.profileName || profile?.name || '',
            exitCode,
          })
        }).catch(() => {
          setCrashData({
            logs,
            profileId: data.profileId,
            accountId: data.accountId || null,
            instancePath: null,
            gameVersion: null,
            loader: null,
            profileName: inst?.profileName || '',
            exitCode,
          })
        })
      }

      setInstances(prev => {
        const next = new Map(prev)

        if (realKey && next.has(realKey)) {
          next.set(realKey, { ...next.get(realKey), state: 'stopped' })
          setTimeout(() => setInstances(p => { const n = new Map(p); n.delete(realKey); instancesRef.current = n; return n }), 3000)
          instancesRef.current = next
          return next
        }

        if (data?.profileId) {
          for (const [k, inst] of next) {
            if (inst.profileId === data.profileId) {
              next.set(k, { ...inst, state: 'stopped' })
              setTimeout(() => setInstances(p => { const n = new Map(p); n.delete(k); instancesRef.current = n; return n }), 3000)
              break
            }
          }
        }
        instancesRef.current = next
        return next
      })

      setLaunchState('idle')
      setProgress(null)
      setLaunchError(null)
      setActiveKey(null)
    })

    cleanupRef.current = [unsubProgress, unsubLog, unsubLogUpdate, unsubStop]
    return () => { cleanupRef.current.forEach(fn => fn?.()) }
  }, [])

  const handleLaunch = useCallback(async (profileId, ramMb, profileName, accountName, serverAddress, accountId) => {
    if (!isElectron && !isTauri) return
    setLaunchState('downloading')
    setLaunchError(null)
    setProgress({ phase: 'starting', log: 'Preparing...', percent: 0 })

    const aid = accountId || ''
    const tempKey = `${profileId}::${aid}`
    setActiveKey(tempKey)
    setInstances(prev => {
      const next = new Map(prev)
      next.set(tempKey, {
        key: tempKey, profileId, accountId: aid,
        profileName: profileName || profileId,
        accountName: accountName || '',
        state: 'downloading', progress: null, logs: [],
      })
      instancesRef.current = next
      return next
    })

    try {
      if (isTauri) {
        const [profilesData, accountsData] = await Promise.all([
          tauriInvoke('get_profiles'),
          tauriInvoke('get_accounts'),
        ])
        const profile = profilesData?.profiles?.find(item => item.id === profileId)
        const account = accountsData?.accounts?.find(item => item.id === aid)
        if (!profile) throw new Error('Không tìm thấy profile Cobblemon SMP')
        if (!account) throw new Error('Không tìm thấy tài khoản đã chọn')
        if (profile.loader !== 'fabric' || profile.gameVersion !== '1.21.1' || profile.loaderVersion !== '0.20.1') {
          throw new Error('Tauri hiện chỉ hỗ trợ Cobblemon SMP: Minecraft 1.21.1 + Fabric 0.20.1')
        }
        const verification = await tauriInvoke('verify_modpack_instance', { instancePath: profile.instancePath })
        if (!verification?.installed) {
          throw new Error(verification?.error || 'Modpack Cobblemon SMP chưa được cài đặt hoặc chưa xác minh')
        }
        updateInstance(tempKey, {
          instancePath: profile.instancePath,
          gameVersion: profile.gameVersion,
          loader: profile.loader,
        })
        const launched = await launchTauriMinecraft({
          gameVersion: profile.gameVersion,
          loaderVersion: profile.loaderVersion,
          username: account.username,
          uuid: account.uuid,
          ramMb: ramMb || (profile.ramGb || 6) * 1024,
          serverAddress: serverAddress || 'play.mineclubvn.com',
          instancePath: profile.instancePath,
        })
        setLaunchState('running')
        setProgress({ phase: 'running', log: `Minecraft đã khởi chạy (PID ${launched.pid})`, percent: 100 })
        updateInstance(tempKey, { state: 'running', pid: launched.pid, logs: ['[Launcher] Đã tạo tiến trình Minecraft'] })
        return
      }

      const result = await window.electronAPI.launchGame({ profileId, ramMb, serverAddress, accountId: aid })
      if (result?.error) throw new Error(result.error)
    } catch (error) {
      const message = error?.message || String(error)
      setLaunchError(message)
      setLaunchState('error')
      setProgress({ phase: 'error', log: message, percent: 0 })
      updateInstance(tempKey, { state: 'error', logs: [`[ERR] ${message}`] })
    }
  }, [updateInstance])

  const handleLaunchReset = useCallback(() => {
    setLaunchState('idle')
    setLaunchError(null)
    setProgress(null)
    if (activeKey) {
      setInstances(prev => { const next = new Map(prev); next.delete(activeKey); return next })
      setActiveKey(null)
    }
  }, [activeKey])

  const handleKillInstance = useCallback((key) => {
    const inst = instances.get(key)
    if (!inst) return
    if (isTauri) {
      tauriInvoke('stop_java_process').then(() => {
        updateInstance(key, { state: 'stopped' })
        setLaunchState('idle')
        setProgress(null)
        setActiveKey(null)
      }).catch(error => setLaunchError(error?.message || String(error)))
      return
    }
    if (isElectron) window.electronAPI.stopGame({ profileId: inst.profileId, accountId: inst.accountId })
  }, [instances, updateInstance])

  const handleCloseRequest = useCallback(async () => {
    if (isElectron) {
      const settings = await window.electronAPI.getSettings()
      if (settings.closeBehavior === 'quit') { window.electronAPI.quitApp(); return }
      if (settings.closeBehavior === 'tray') { window.electronAPI.closeWindow(); return }
    } else if (isTauri) {
      const settings = await tauriInvoke('get_settings')
      if (settings.closeBehavior === 'quit') { await tauriInvoke('quit_app'); return }
      // Tray support is not implemented in Tauri yet; retain the confirmation flow.
    } else {
      return
    }
    setShowCloseModal(true)
  }, [])

  const instanceList = Array.from(instances.values())

  function renderPage() {
    return (
      <div className="relative flex-1 min-h-0 overflow-hidden">
        <HomePage
          launchState={launchState}
          progress={progress}
          launchError={launchError}
          onLaunch={handleLaunch}
          onLaunchReset={handleLaunchReset}
          instances={instanceList}
          onKillInstance={handleKillInstance}
          onLogPanelOpen={setLogPanelOpen}
        />
      </div>
    )
  }

  return (
    <div className="w-screen h-screen flex flex-col overflow-hidden relative z-10" style={{ background: 'transparent' }}>
      <TitleBar instances={instanceList} onKillInstance={handleKillInstance} onCloseRequest={handleCloseRequest} onOpenSettings={() => setSettingsOpen(true)} />
      <div className="flex flex-1 overflow-hidden relative">
        <main className="flex-1 flex flex-col overflow-hidden min-h-0 relative">
          <div className="h-[48px] flex-shrink-0" aria-hidden="true" />
          {renderPage()}
        </main>
      </div>
      {crashData && (
        <Suspense fallback={null}>
          <CrashAnalyzerModal
            crashData={crashData}
            onClose={() => setCrashData(null)}
          />
        </Suspense>
      )}

      {settingsOpen && (
        <Suspense fallback={null}>
          <SettingsPage onClose={() => setSettingsOpen(false)} />
        </Suspense>
      )}

      {showCloseModal && (
        <CloseModal onClose={() => setShowCloseModal(false)} />
      )}
      <UpdateModal />
      <CursorTrail />
      <TooltipProvider />
    </div>
  )
}

export default function App() {
  const [initialSettings, setInitialSettings] = useState(null)
  const [initialSetupOpen, setInitialSetupOpen] = useState(false)
  const [initialSetupChecked, setInitialSetupChecked] = useState(false)

  useEffect(() => {
    loadAppSettings().then(s => {
      setInitialSettings(s)
      applyAppSettings(s)
    }).catch(() => {})
  }, [])

  useEffect(() => {
    isInitialSetupRequired().then(required => {
      setInitialSetupOpen(required)
      setInitialSetupChecked(true)
    }).catch(() => setInitialSetupChecked(true))
  }, [])

  return (
    <LangProvider>
      <AccountsProvider>
          <AppInner />
          {initialSetupChecked && initialSetupOpen && (
            <InitialSetup
              initialSettings={initialSettings || {}}
              onComplete={(settings) => {
                setInitialSettings(settings)
                setInitialSetupOpen(false)
              }}
            />
          )}
      </AccountsProvider>
    </LangProvider>
  )
}
564

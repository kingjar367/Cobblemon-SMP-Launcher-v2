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















 
















import { useState, useEffect, useCallback, createContext, useContext } from 'react'
import { offlineUUID } from '../utils/offlineUUID'
import { isTauri, tauriInvoke } from '../utils/desktopBridge'

const isElectron = typeof window !== 'undefined' && window.electronAPI

const localFallback = {
  get: () => {
    try { return JSON.parse(localStorage.getItem('cobblemon_smp_accounts') || '{"accounts":[],"selectedId":null}') }
    catch { return { accounts: [], selectedId: null } }
  },
  set: (data) => localStorage.setItem('cobblemon_smp_accounts', JSON.stringify(data)),
}

export const AccountsContext = createContext(null)

export function AccountsProvider({ children }) {
  const [accounts, setAccounts]     = useState([])
  const [selectedId, setSelectedId] = useState(null)
  const [loading, setLoading]       = useState(true)

  useEffect(() => {
    async function load() {
      const data = isElectron
        ? await window.electronAPI.getAccounts()
        : isTauri ? await tauriInvoke('get_accounts') : localFallback.get()
      setAccounts(data.accounts || [])
      setSelectedId(data.selectedId ?? null)
      setLoading(false)
    }
    load()
  }, [])

  const addAccount = useCallback(async (account) => {
    
    const localUuid = offlineUUID(account.username)

    const newAccount = {
      id: localUuid,
      uuid: localUuid,
      createdAt: new Date().toISOString(),
      ...account,
    }

    let result
    if (isElectron) {
      result = await window.electronAPI.addAccount(newAccount)
    } else if (isTauri) {
      result = await tauriInvoke('add_account', { account: newAccount })
    } else {
      const data = localFallback.get()
      const exists = data.accounts.find(a => a.username === newAccount.username && a.type === newAccount.type)
      if (exists) return { error: 'Tài khoản đã tồn tại' }
      data.accounts.push(newAccount)
      if (!data.selectedId) data.selectedId = newAccount.id
      localFallback.set(data)
      result = { ok: true, data }
    }
    if (result.error) return result
    setAccounts(result.data.accounts || [])
    setSelectedId(result.data.selectedId ?? null)
    return result
  }, [])

  const removeAccount = useCallback(async (id) => {
    let result
    if (isElectron) {
      result = await window.electronAPI.removeAccount(id)
    } else if (isTauri) {
      result = await tauriInvoke('remove_account', { id })
    } else {
      const data = localFallback.get()
      data.accounts = data.accounts.filter(a => a.id !== id)
      if (data.selectedId === id) data.selectedId = data.accounts[0]?.id ?? null
      localFallback.set(data)
      result = { ok: true, data }
    }
    setAccounts(result.data.accounts || [])
    setSelectedId(result.data.selectedId ?? null)
  }, [])

  const selectAccount = useCallback(async (id) => {
    let result
    if (isElectron) {
      result = await window.electronAPI.selectAccount(id)
    } else if (isTauri) {
      result = await tauriInvoke('select_account', { id })
    } else {
      const data = localFallback.get()
      data.selectedId = id
      localFallback.set(data)
      result = { ok: true, data }
    }
    setSelectedId(result.data.selectedId ?? null)
  }, [])

  const selectedAccount = accounts.find(a => a.id === selectedId) ?? null

  return (
    <AccountsContext.Provider value={{
      accounts, selectedId, selectedAccount, loading,
      addAccount, removeAccount, selectAccount,
    }}>
      {children}
    </AccountsContext.Provider>
  )
}

export function useAccounts() {
  const ctx = useContext(AccountsContext)
  if (!ctx) throw new Error('useAccounts must be used inside AccountsProvider')
  return ctx
}

160

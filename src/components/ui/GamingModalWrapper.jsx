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

import { createContext, useContext } from 'react'

export const ModalCloseContext = createContext(null)

export function useModalClose(fallbackOnClose) {
  const ctx = useContext(ModalCloseContext)
  return ctx ?? fallbackOnClose
}

export default function GamingModalWrapper({ children, onClose, className = '', style = {} }) {
  return (
    <ModalCloseContext.Provider value={onClose}>
      <div className={className} style={style}>
        {children}
      </div>
    </ModalCloseContext.Provider>
  )
}

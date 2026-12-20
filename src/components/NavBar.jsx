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
import { Gear } from '@phosphor-icons/react'
import { useLang } from '../i18n/LangProvider'

export default function NavBar({ onOpenSettings, hidden }) {
  const { t } = useLang()

  return (
    <nav className={`relative z-40 flex-shrink-0 w-full h-[48px] flex items-center justify-end pl-6 pr-[112px] transition-all duration-300 ${
      hidden ? 'opacity-0 pointer-events-none' : 'opacity-100'
    }`}>

      {}
      {}
      <div>
        <button
          onClick={onOpenSettings}
          data-tip={t('sidebar.settings')}
          className="w-10 h-10 rounded-xl flex items-center justify-center transition-all hover:scale-105 text-white/80 hover:text-amber-300 hover:bg-white/5"
        >
          <Gear size={23} weight="duotone" />
        </button>
      </div>
    </nav>
  )
}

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
































import { useState, useEffect } from 'react'
import { Icons } from './tab/shared'
import GeneralTab from './tab/GeneralTab'
import { useLang } from '../../i18n/LangProvider'
import { useModalClose } from '../ui/GamingModalWrapper'

export default function ProfileSettingsPanel({ profile, onClose: onCloseProp, onProfileUpdated, accountId, onRepair, repairing }) {
  const { t } = useLang()
  const onClose = useModalClose(onCloseProp)

  const tabs = [
    { id: 'general', labelKey: 'profileSettings.tabs.general', icon: Icons.settings, component: GeneralTab },
  ]

  const [activeTab, setActiveTab] = useState('general')

  useEffect(() => { setActiveTab('general') }, [profile?.id])

  useEffect(() => {
    const handler = e => { if (e.key === 'Escape') onClose?.() }
    window.addEventListener('keydown', handler)
    return () => window.removeEventListener('keydown', handler)
  }, [onClose])

  const currentTab = tabs.find(tab => tab.id === activeTab) || tabs[0]
  const TabComponent = currentTab?.component

  if (!profile) return null

  return (
    <div className="flex flex-col h-full overflow-hidden">
      {}
      <div className="flex-shrink-0 flex items-center gap-3 px-6 py-4 border-b border-white/8 bg-white/[.025]">
        <button
          onClick={onClose}
          className="w-9 h-9 flex items-center justify-center rounded-xl text-white/45 hover:text-amber-300 hover:bg-white/8 transition-all flex-shrink-0"
          title={t('profileSettings.back')}
        >
          {Icons.back}
        </button>
        <div className="min-w-0 flex-1">
          <h3 className="text-base font-bold text-white truncate">{profile.name}</h3>
          <p className="text-[10px] text-white/30 mt-0.5">
            {profile.loader
              ? `${profile.loader.charAt(0).toUpperCase() + profile.loader.slice(1)} ${profile.gameVersion}`
              : profile.gameVersion
            }
          </p>
        </div>
      </div>

      {}
      <div className="flex-shrink-0 flex gap-2 px-6 border-b border-white/8 bg-black/10">
        {tabs.map(tab => (
          <button key={tab.id} onClick={() => setActiveTab(tab.id)}
            className={`flex items-center gap-2 px-5 py-3 text-sm font-semibold border-b-2 transition-all duration-150 -mb-px ${
              activeTab === tab.id
                ? 'border-amber-500 text-amber-400'
                : 'border-transparent text-white/35 hover:text-white/60 hover:border-white/15'
            }`}>
            <span className={activeTab === tab.id ? 'text-amber-400' : 'text-white/25'}>
              {tab.icon}
            </span>
            {t(tab.labelKey)}
          </button>
        ))}
      </div>

      {}
      <div className="flex-1 overflow-y-auto" style={{ scrollbarColor: 'rgba(255,255,255,0.08) transparent' }}>
        {TabComponent && (
          <TabComponent
            profile={profile}
            onProfileUpdated={onProfileUpdated}
            accountId={accountId}
            onRepair={onRepair}
            repairing={repairing}
          />
        )}
      </div>
    </div>
  )
}

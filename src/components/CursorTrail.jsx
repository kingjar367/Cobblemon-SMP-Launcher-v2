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

import { useEffect, useRef, useState } from 'react'
import { createPortal } from 'react-dom'
import { loadAppSettings } from '../utils/appSettings'

const MAX_PARTICLES = 18
const SHARD_COLORS = ['#e7bd62', '#42d6b0', '#ff806f']

export default function CursorTrail() {
  const [particles, setParticles] = useState([])
  const [enabled, setEnabled] = useState(true)
  const lastPos = useRef(null)
  const lastSpawn = useRef(0)
  const counter = useRef(0)

  useEffect(() => {
    let mounted = true
    loadAppSettings().then(s => { if (mounted) setEnabled(s.starTrail !== false) })

    function onSettings(e) {
      if (e.detail) {
        setEnabled(e.detail.starTrail !== false)
      } else {
        loadAppSettings().then(s => setEnabled(s.starTrail !== false))
      }
    }
    window.addEventListener('cobblemon-settings-changed', onSettings)
    return () => {
      mounted = false
      window.removeEventListener('cobblemon-settings-changed', onSettings)
    }
  }, [])

  useEffect(() => {
    function onMove(e) {
      const now = performance.now()
      const x = e.clientX
      const y = e.clientY
      const last = lastPos.current
      if (!last) {
        lastPos.current = { x, y }
        return
      }
      const dist = Math.hypot(x - last.x, y - last.y)
      if (dist < 20) return
      if (now - lastSpawn.current < 72) return
      lastSpawn.current = now
      lastPos.current = { x, y }

      const id = ++counter.current
      const size = 6 + Math.random() * 7
      const dur = 560 + Math.random() * 360
      const rot = Math.random() * 360
      const delay = Math.random() * 70
      const dx = (Math.random() - 0.5) * 54
      const dy = (Math.random() - 0.5) * 54
      const color = SHARD_COLORS[id % SHARD_COLORS.length]

      setParticles(prev => {
        const next = [...prev, { id, x, y, size, dur, rot, delay, dx, dy, color }]
        return next.length > MAX_PARTICLES ? next.slice(next.length - MAX_PARTICLES) : next
      })
      setTimeout(() => {
        setParticles(prev => prev.filter(p => p.id !== id))
      }, dur + delay + 200)
    }
    window.addEventListener('mousemove', onMove)
    return () => window.removeEventListener('mousemove', onMove)
  }, [])

  if (!enabled) return null

  return createPortal(
    <div className="fixed inset-0 pointer-events-none overflow-hidden" style={{ zIndex: 2147483647 }}>
      {particles.map(p => (
        <div
          key={p.id}
          className="cursor-shard absolute"
          style={{
            left: p.x,
            top: p.y,
            width: p.size,
            height: p.size,
            ['--rot']: `${p.rot}deg`,
            ['--dx']: `${p.dx}px`,
            ['--dy']: `${p.dy}px`,
            animationDuration: `${p.dur}ms`,
            animationDelay: `${p.delay}ms`,
          }}
        >
          <svg viewBox="0 0 24 24" width="100%" height="100%">
            <path d="M12 1 21 8 12 23 3 8Z" fill={p.color} stroke="#fff1c8" strokeWidth=".8" />
            <path d="M3 8h18M8 8l4 15 4-15" fill="none" stroke="#fff7df" strokeOpacity=".8" strokeWidth=".8" />
          </svg>
        </div>
      ))}
      <style>{`
        .cursor-shard{opacity:0;filter:drop-shadow(0 0 3px rgba(231,189,98,.8)) drop-shadow(0 0 9px rgba(42,190,154,.48));animation-name:shard-drift;animation-timing-function:cubic-bezier(.2,.65,.3,1);animation-fill-mode:both}
        @keyframes shard-drift{
          0%{opacity:0;transform:translate(-50%,-50%) rotate(var(--rot,0deg)) scale(.25)}
          24%{opacity:.95;transform:translate(-50%,-50%) rotate(calc(var(--rot,0deg) + 35deg)) scale(1)}
          100%{opacity:0;transform:translate(calc(-50% + var(--dx,0px)),calc(-50% + var(--dy,0px))) rotate(calc(var(--rot,0deg) + 150deg)) scale(.12)}
        }
      `}</style>
    </div>,
    document.body
  )
}

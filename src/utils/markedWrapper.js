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















 
















import './marked.min.js'

const m = globalThis.marked || (typeof marked !== 'undefined' ? marked : null)

export const markedParse = m
  ? (text, opts) => m.parse(text, opts)
  : (text) => `<p>${text}</p>`


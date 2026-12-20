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

'use strict'

const controllers = new Map()
const actions = new Map()

function startOp(name) {
  controllers.delete(name)
  actions.delete(name)
  controllers.set(name, new AbortController())
}
function endOp(name) {
  controllers.delete(name)
  actions.delete(name)
}
function abortOp(name) {
  const c = controllers.get(name)
  if (c) c.abort()
}
function getSignal(name) {
  return controllers.get(name)?.signal || null
}
function isAborted(name) {
  const c = controllers.get(name)
  return c ? c.signal.aborted : false
}
function isOpActive(name) {
  return controllers.has(name)
}

function setAction(name, action) {
  if (action) actions.set(name, action)
}
function getAction(name) {
  return actions.get(name) || 'pause'
}

module.exports = { startOp, endOp, abortOp, getSignal, isAborted, isOpActive, setAction, getAction }

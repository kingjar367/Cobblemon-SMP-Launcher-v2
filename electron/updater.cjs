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

const { app } = require('electron')
const path = require('path')
const https = require('https')
const fs = require('fs')
const os = require('os')

const UPDATE_MANIFEST = 'https://raw.githubusercontent.com/kingjar367/Cobblemon-SMP-Launcher-v2/main/updates/stable/latest.json'

function httpGetJson(url) {
  return new Promise((resolve, reject) => {
    const headers = { 'User-Agent': 'Cobblemon-SMP-Launcher', Accept: 'application/json' }
    const req = https.get(url, { headers }, (res) => {
      if (res.statusCode >= 300 && res.statusCode < 400 && res.headers.location) {
        res.resume()
        return httpGetJson(res.headers.location).then(resolve).catch(reject)
      }
      let data = ''
      res.on('data', c => { data += c })
      res.on('end', () => {
        if (res.statusCode !== 200) return reject(new Error(`HTTP ${res.statusCode}`))
        try { resolve(JSON.parse(data)) } catch (e) { reject(e) }
      })
    })
    req.on('error', reject)
  })
}

function compareVersions(a, b) {
  const pa = String(a || '').split('.').map(Number)
  const pb = String(b || '').split('.').map(Number)
  for (let i = 0; i < Math.max(pa.length, pb.length); i++) {
    const x = pa[i] || 0
    const y = pb[i] || 0
    if (x > y) return 1
    if (x < y) return -1
  }
  return 0
}

async function checkUpdate() {
  if (process.platform !== 'win32') return { ok: true, supported: false }
  try {
    const release = await httpGetJson(UPDATE_MANIFEST)
    const current = app.getVersion() || '0.0.0'
    const latest = String(release.version || '').replace(/^v/i, '')
    const assetUrl = release.installer_url
    const hasUpdate = compareVersions(latest, current) > 0
    return {
      ok: true,
      supported: Boolean(assetUrl),
      hasUpdate,
      current,
      latest,
      assetName: assetUrl ? 'Cobblemon SMP Launcher installer' : undefined,
      assetSize: release.installer_size,
      assetUrl,
    }
  } catch (e) {
    return { ok: false, error: e.message }
  }
}

function downloadFile(url, destPath, onProgress) {
  return new Promise((resolve, reject) => {
    const headers = { 'User-Agent': 'Cobblemon-SMP-Launcher', Accept: 'application/octet-stream' }
    const req = https.get(url, { headers }, (res) => {
      if (res.statusCode >= 300 && res.statusCode < 400 && res.headers.location) {
        res.resume()
        return downloadFile(res.headers.location, destPath, onProgress).then(resolve).catch(reject)
      }
      if (res.statusCode !== 200) { res.resume(); return reject(new Error(`HTTP ${res.statusCode}`)) }
      const total = parseInt(res.headers['content-length'] || '0', 10)
      let downloaded = 0
      const ws = fs.createWriteStream(destPath)
      res.on('data', chunk => {
        downloaded += chunk.length
        onProgress?.({ downloaded, total })
      })
      res.pipe(ws)
      ws.on('finish', () => {
        if (total > 0 && downloaded !== total) {
          return reject(new Error(`File tải không đầy đủ (${downloaded}/${total} bytes)`))
        }
        resolve(destPath)
      })
      ws.on('error', reject)
      res.on('error', reject)
    })
    req.on('error', reject)
  })
}

async function downloadUpdateToTemp(url, onProgress) {
  const dir = fs.mkdtempSync(path.join(os.tmpdir(), 'cobblemon-smp-update-'))
  const dest = path.join(dir, 'cobblemon-smp-launcher-setup.exe')
  await downloadFile(url, dest, onProgress)
  return dest
}

function getInstallerArgs(executablePath = process.execPath) {
  // Electron and Tauri use different default NSIS install directories on
  // Windows. Pass the current Electron install directory explicitly so the
  // Tauri migration installer replaces this installation instead of creating
  // a second launcher beside it. NSIS requires /D=... to be the final argument.
  const installDir = path.dirname(executablePath)
  return ['/S', `/D=${installDir}`]
}

function installUpdate(installerPath) {
  const { spawn } = require('child_process')
  const child = spawn(installerPath, getInstallerArgs(), { detached: true, stdio: 'ignore', windowsHide: true })
  child.unref()
}

module.exports = { checkUpdate, downloadUpdateToTemp, getInstallerArgs, installUpdate }

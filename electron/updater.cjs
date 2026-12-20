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

// Repository mã nguồn hiện ở chế độ riêng tư; không thể dùng làm nguồn cập nhật cho người chơi.
const REPO = (process.env.COBBLEMON_LAUNCHER_RELEASE_REPO || '').replace(/^https:\/\/github\.com\//, '').replace(/\.git$/, '')
const TOKEN = process.env.GITHUB_TOKEN || process.env.GH_TOKEN || ''

function httpGetJson(url) {
  return new Promise((resolve, reject) => {
    const headers = { 'User-Agent': 'Cobblemon-SMP-Launcher', Accept: 'application/vnd.github+json' }
    if (TOKEN) headers.Authorization = `Bearer ${TOKEN}`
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

async function getLatestRelease() {
  if (!REPO) throw new Error('Chưa cấu hình kho phát hành launcher công khai.')
  return httpGetJson(`https://api.github.com/repos/${REPO}/releases/latest`)
}

async function checkUpdate() {
  if (process.platform !== 'win32') return { ok: true, supported: false }
  if (!REPO) return { ok: true, supported: false, reason: 'Chưa cấu hình kho phát hành công khai.' }
  try {
    const release = await getLatestRelease()
    const current = app.getVersion() || '0.0.0'
    const latest = String(release.tag_name || '').replace(/^v/i, '')
    const asset = (release.assets || []).find(a => /Setup.*\.exe$/i.test(a.name))
    const hasUpdate = compareVersions(latest, current) > 0
    return {
      ok: true,
      supported: true,
      hasUpdate,
      current,
      latest,
      assetName: asset?.name,
      assetSize: asset?.size,
      assetUrl: asset?.browser_download_url,
    }
  } catch (e) {
    return { ok: false, error: e.message }
  }
}

function downloadFile(url, destPath, onProgress) {
  return new Promise((resolve, reject) => {
    const headers = { 'User-Agent': 'Cobblemon-SMP-Launcher', Accept: 'application/octet-stream' }
    if (TOKEN) headers.Authorization = `Bearer ${TOKEN}`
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

function installUpdate(installerPath) {
  const { spawn } = require('child_process')
  const child = spawn(installerPath, [], { detached: true, stdio: 'ignore' })
  child.unref()
}

module.exports = { checkUpdate, downloadUpdateToTemp, installUpdate }

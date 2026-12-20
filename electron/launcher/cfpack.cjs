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

const fs = require('fs')
const path = require('path')
const https = require('https')
const http = require('http')
const crypto = require('crypto')

const AdmZip = require('adm-zip')

const { downloadFile } = require('./dataSync.cjs')
const { PACK_CURSEFORGE_PROJECT_ID } = require('./launcherConfig.cjs')

const CF_API_BASE = 'https://api.curseforge.com/v1'
const CF_PROXY_BASE = 'https://api.curse.tools/v1/cf'
// Set only after Cobblemon SMP's own modpack has been published on CurseForge.
// Never point this at an unrelated public pack just because it shares the name.
const CF_MOD_ID = Number.parseInt(process.env.COBBLEMON_PACK_CURSEFORGE_PROJECT_ID || String(PACK_CURSEFORGE_PROJECT_ID || 0), 10) || 0
const CF_GAME_VERSION = '1.21.1'
const CF_USER_AGENT = 'Cobblemon-SMP-Launcher/0.2.20'

const CF_API_KEY = process.env.CF_API_KEY || ''

function packVersionFilePath(instancePath) {
  return path.join(instancePath, '.cfpack-version')
}

function managedFilesPath(instancePath) {
  return path.join(instancePath, '.cobblemon-smp-managed-files.json')
}

const MANAGED_ROOTS = new Set(['mods', 'config', 'kubejs', 'resourcepacks', 'shaderpacks', 'defaultconfigs', 'global_packs'])

function safePackPath(input) {
  const value = String(input || '').replace(/\\/g, '/')
  if (!value || value.startsWith('/') || /^[a-z]:/i.test(value) || value.includes('\0')) return null
  const parts = value.split('/')
  if (parts.some(part => !part || part === '.' || part === '..')) return null
  if (!MANAGED_ROOTS.has(parts[0])) return null
  if (/^(options\.txt|servers\.dat)$/i.test(value) || value.includes('_IAS_ACCOUNTS_DO_NOT_SEND_TO_ANYONE')) return null
  return parts.join('/')
}

function sha256File(filePath) {
  return crypto.createHash('sha256').update(fs.readFileSync(filePath)).digest('hex')
}

function assertNoSymlinkPath(baseDir, rel) {
  let current = baseDir
  for (const part of rel.split('/')) {
    current = path.join(current, part)
    if (!fs.existsSync(current)) continue
    if (fs.lstatSync(current).isSymbolicLink()) throw new Error(`Từ chối đường dẫn chứa symbolic link: ${rel}`)
  }
}

function readManagedFiles(instancePath) {
  try {
    const data = JSON.parse(fs.readFileSync(managedFilesPath(instancePath), 'utf8'))
    return data && data.files && typeof data.files === 'object' ? data.files : {}
  } catch { return {} }
}

function collectSafeOverrides(zipPath, overridesDir, stageDir) {
  const zip = new AdmZip(zipPath)
  const result = []
  for (const entry of zip.getEntries()) {
    if (entry.isDirectory || !entry.entryName.startsWith(overridesDir + '/')) continue
    const rel = safePackPath(entry.entryName.slice(overridesDir.length + 1))
    if (!rel) continue
    const dest = path.join(stageDir, ...rel.split('/'))
    fs.mkdirSync(path.dirname(dest), { recursive: true })
    fs.writeFileSync(dest, entry.getData())
    result.push(rel)
  }
  return result
}

function applyManagedFiles(instancePath, stageDir, stagedPaths, packVersion) {
  const oldManaged = readManagedFiles(instancePath)
  const nextManaged = {}
  const changed = []
  const created = []
  const backupDir = path.join(stageDir, '.rollback')
  fs.mkdirSync(backupDir, { recursive: true })

  try {
    for (const rel of stagedPaths) {
      const safe = safePackPath(rel)
      if (!safe) throw new Error(`Đường dẫn tệp modpack không hợp lệ: ${rel}`)
      const src = path.join(stageDir, ...safe.split('/'))
      const dest = path.join(instancePath, ...safe.split('/'))
      assertNoSymlinkPath(instancePath, safe)
      const nextHash = sha256File(src)
      fs.mkdirSync(path.dirname(dest), { recursive: true })

      if (fs.existsSync(dest)) {
        const currentHash = sha256File(dest)
        if (currentHash !== nextHash) {
          if (oldManaged[safe] !== currentHash) {
            throw new Error(`Phát hiện tệp do người chơi tự quản lý hoặc đã chỉnh sửa: ${safe}. Launcher không ghi đè tệp này.`)
          }
          const backup = path.join(backupDir, ...safe.split('/'))
          fs.mkdirSync(path.dirname(backup), { recursive: true })
          fs.copyFileSync(dest, backup)
          changed.push({ dest, backup })
        }
      } else {
        created.push(dest)
      }

      if (!fs.existsSync(dest) || sha256File(dest) !== nextHash) {
        const temp = `${dest}.cobblemon-tmp`
        fs.copyFileSync(src, temp)
        fs.renameSync(temp, dest)
      }
      nextManaged[safe] = nextHash
    }

    for (const [rel, oldHash] of Object.entries(oldManaged)) {
      if (Object.prototype.hasOwnProperty.call(nextManaged, rel)) continue
      const safe = safePackPath(rel)
      if (!safe) continue
      const dest = path.join(instancePath, ...safe.split('/'))
      assertNoSymlinkPath(instancePath, safe)
      if (fs.existsSync(dest) && sha256File(dest) === oldHash) {
        const backup = path.join(backupDir, ...safe.split('/'))
        fs.mkdirSync(path.dirname(backup), { recursive: true })
        fs.copyFileSync(dest, backup)
        changed.push({ dest, backup })
        fs.rmSync(dest, { force: true })
      }
    }

    const metaPath = managedFilesPath(instancePath)
    const metaTemp = `${metaPath}.tmp`
    fs.writeFileSync(metaTemp, JSON.stringify({ packVersion, files: nextManaged }, null, 2), 'utf8')
    fs.renameSync(metaTemp, metaPath)
  } catch (error) {
    for (const dest of created.reverse()) {
      try { fs.rmSync(dest, { force: true }) } catch {}
    }
    for (const item of changed.reverse()) {
      try { fs.copyFileSync(item.backup, item.dest) } catch {}
    }
    throw error
  }
}

function apiFetch(urlPath, retries = 6) {
  return new Promise((resolve, reject) => {
    if (!CF_API_KEY) {
      return reject(new Error('Thiếu CurseForge API key — vào https://console.curseforge.com/ tạo key rồi điền vào build-env.cjs (CF_API_KEY)'))
    }
    const req = https.get(CF_API_BASE + urlPath, {
      headers: {
        'x-api-key': CF_API_KEY,
        Accept: 'application/json',
        'User-Agent': CF_USER_AGENT,
      },
    }, (res) => {
      if (res.statusCode >= 300 && res.statusCode < 400 && res.headers.location) {
        res.resume()
        return apiFetch(res.headers.location, retries).then(resolve).catch(reject)
      }
      let data = ''
      res.on('data', c => { data += c })
      res.on('end', () => {
        if (res.statusCode === 200) {
          try {
            const j = JSON.parse(data)
            return resolve(j.data)
          } catch (e) { return reject(e) }
        }
        if ((res.statusCode === 403 || res.statusCode === 429 || res.statusCode >= 500) && retries > 0) {
          const delay = Math.min(10000, 1000 * Math.pow(2, 6 - retries))
          setTimeout(() => apiFetch(urlPath, retries - 1).then(resolve).catch(reject), delay)
          return
        }
        const hint = res.statusCode === 403
          ? ' — CurseForge đang tạm thời chặn (giới hạn tần suất hoặc sự cố CloudFront), chờ 1-2 phút rồi thử lại'
          : ''
        reject(new Error(`CurseForge API HTTP ${res.statusCode} (${urlPath})${hint}`))
      })
    })
    req.on('error', reject)
  })
}

function httpGetFollow(url, headers = {}, retries = 3) {
  return new Promise((resolve, reject) => {
    const attempt = (u, left) => {
      const client = u.startsWith('https') ? https : http
      const req = client.get(u, { headers: { 'User-Agent': CF_USER_AGENT, ...headers } }, (res) => {
        if (res.statusCode >= 300 && res.statusCode < 400 && res.headers.location) {
          res.resume()
          return attempt(new URL(res.headers.location, u).toString(), left)
        }
        let data = ''
        res.on('data', c => { data += c })
        res.on('end', () => {
          if (res.statusCode === 200) return resolve(data)
          if ((res.statusCode === 403 || res.statusCode === 429 || res.statusCode >= 500) && left > 0) {
            setTimeout(() => attempt(u, left - 1), 1000 * Math.pow(2, 3 - left))
            return
          }
          reject(new Error(`HTTP ${res.statusCode}: ${u}`))
        })
      })
      req.on('error', () => {
        if (left > 0) setTimeout(() => attempt(u, left - 1), 1000)
        else reject(new Error(`Request failed: ${u}`))
      })
    }
    attempt(url, retries)
  })
}

async function proxyFetch(urlPath) {
  const data = await httpGetFollow(CF_PROXY_BASE + urlPath, {}, 3)
  return JSON.parse(data).data
}

async function apiFetchEither(urlPath) {
  try { return await proxyFetch(urlPath) } catch {}
  if (CF_API_KEY) {
    try { return await apiFetch(urlPath) } catch {}
  }
  throw new Error(`CurseForge API HTTP — proxy và API chính đều lỗi (${urlPath})`)
}

async function getLatestPackFile() {
  if (!CF_MOD_ID) throw new Error('Modpack Cobblemon SMP chưa được xuất bản lên CurseForge. Cần cấu hình Project ID của chính modpack này trước khi bật tải tự động.')
  const files = await apiFetchEither(`/mods/${CF_MOD_ID}/files?gameVersion=${encodeURIComponent(CF_GAME_VERSION)}&pageSize=1&sortField=dateCreated&sortOrder=desc`)
  const f = files?.[0]
  if (!f) throw new Error('Không tìm thấy file modpack mới nhất trên CurseForge')
  return { fileId: f.id, fileName: f.fileName, fileDate: f.fileDate }
}

async function getDownloadUrl(modId, fileId, retries = 6) {
  const urlPath = `/mods/${modId}/files/${fileId}/download-url`
  try { return await proxyFetch(urlPath) } catch {}
  if (CF_API_KEY) {
    try { return await apiFetch(urlPath, retries) } catch {}
  }
  throw new Error(`Không lấy được link tải file ${fileId} (proxy và API chính đều lỗi)`)
}

function httpHead(url, retries = 3) {
  return new Promise((resolve, reject) => {
    const req = https.request(url, { method: 'HEAD', headers: { 'User-Agent': CF_USER_AGENT } }, (res) => {
      res.resume()
      if (res.statusCode >= 300 && res.statusCode < 400 && res.headers.location) {
        return resolve(httpHead(res.headers.location, retries))
      }
      const len = parseInt(res.headers['content-length'] || '0', 10) || 0
      if (len === 0 && retries > 0) {
        setTimeout(() => httpHead(url, retries - 1).then(resolve).catch(reject), 500)
        return
      }
      resolve(len)
    })
    req.on('error', reject)
    req.end()
  })
}

async function mapLimit(items, limit, fn) {
  const results = new Array(items.length)
  let idx = 0
  async function worker() {
    while (true) {
      const i = idx++
      if (i >= items.length) return
      results[i] = await fn(items[i], i)
    }
  }
  await Promise.all(Array.from({ length: Math.min(limit, items.length) }, () => worker()))
  return results
}

function packCacheDir(instancePath, fileId) {
  const hash = crypto.createHash('sha1').update(String(fileId)).digest('hex').slice(0, 16)
  return path.join(instancePath, '.cobblemon-smp-sync-cache', 'cfpack-' + hash)
}

async function readPackManifest(zipPath) {
  const zip = new AdmZip(zipPath)
  const entries = zip.getEntries()
  const manifestEntry = entries.find(e => !e.isDirectory && (e.entryName === 'manifest.json' || e.entryName === '.minecraft/manifest.json'))
  if (!manifestEntry) throw new Error('File modpack không có manifest.json')
  let manifest
  try { manifest = JSON.parse(zip.readAsText(manifestEntry, 'utf8')) } catch (e) { throw new Error(`manifest.json không đọc được: ${e.message}`) }
  if (manifest.minecraft?.version !== '1.21.1') throw new Error(`Modpack yêu cầu Minecraft ${manifest.minecraft?.version || 'không xác định'}, launcher chỉ hỗ trợ 1.21.1.`)
  const loaderOk = Array.isArray(manifest.minecraft?.modLoaders) && manifest.minecraft.modLoaders.some(loader => loader?.primary && /^fabric-0\.20\.1(?:$|[-+])/i.test(loader.id || ''))
  if (!loaderOk) throw new Error('Modpack không khai báo Fabric Loader 0.20.1. Từ chối cài đặt để tránh sai phiên bản.')
  const files = Array.isArray(manifest.files) ? manifest.files.filter(f => f && f.required !== false) : []
  if (files.some(f => !Number.isInteger(f.projectID) || !Number.isInteger(f.fileID) || f.projectID <= 0 || f.fileID <= 0)) {
    throw new Error('Manifest modpack chứa projectID/fileID không hợp lệ.')
  }
  const rootEntry = manifestEntry.entryName.split('/')[0] === 'manifest.json' ? null : '.minecraft'
  const overridesDir = [rootEntry, manifest.overrides || 'overrides'].filter(Boolean).join('/')
  const hasOverrides = entries.some(e => !e.isDirectory && e.entryName.startsWith(overridesDir + '/'))
  return { manifest, files, overridesDir, hasOverrides, rootEntry }
}

async function checkCfPack(profile) {
  if (!profile?.instancePath) return { ok: false, error: 'no_instance' }
  try {
    const latest = await getLatestPackFile()
    const local = fs.existsSync(packVersionFilePath(profile.instancePath))
      ? fs.readFileSync(packVersionFilePath(profile.instancePath), 'utf8').trim()
      : null
    const managed = readManagedFiles(profile.instancePath)
    if (local && Object.keys(managed).length === 0) {
      return { ok: false, error: 'Không tìm thấy danh sách tệp modpack đã xác minh. Cần cài đặt lại modpack an toàn.' }
    }
    for (const [rel, expectedHash] of Object.entries(managed)) {
      const safe = safePackPath(rel)
      if (!safe) return { ok: false, error: `Danh sách tệp modpack có đường dẫn không hợp lệ: ${rel}` }
      assertNoSymlinkPath(profile.instancePath, safe)
      const filePath = path.join(profile.instancePath, ...safe.split('/'))
      if (!fs.existsSync(filePath) || sha256File(filePath) !== expectedHash) {
        return { ok: false, error: `Tệp modpack đã bị thiếu hoặc thay đổi: ${safe}. Launcher không tự ghi đè dữ liệu này.` }
      }
    }
    const localId = parseInt(local, 10) || 0
    return {
      ok: true,
      installed: !!local,
      hasUpdate: localId !== latest.fileId,
      local: local || null,
      latest: latest.fileName,
      fileId: latest.fileId,
    }
  } catch (e) {
    return { ok: false, error: e.message }
  }
}

async function runCfPackInstall(profile, onProgress) {
  const instancePath = profile?.instancePath
  if (!instancePath) throw new Error('Profile không có instancePath')
  const { startOp, endOp, isAborted, getSignal, getAction } = require('./abortControl.cjs')
  startOp('cfpack')
  const abortedErr = Object.assign(new Error('aborted'), { aborted: true })
  function checkAbort() { if (isAborted('cfpack')) throw abortedErr }

  let cacheDir = null
  let synced = false
  try {
    onProgress({ phase: 'check', item: 'Kiểm tra cập nhật', percent: 0, log: 'Đang kiểm tra modpack trên CurseForge...' })
    const latest = await getLatestPackFile()
    const packUrl = await getDownloadUrl(CF_MOD_ID, latest.fileId)
    onProgress({ phase: 'check', item: 'Kiểm tra cập nhật', percent: 100, log: `Có bản modpack mới: ${latest.fileName}` })
    checkAbort()

    cacheDir = packCacheDir(instancePath, latest.fileId)
    fs.mkdirSync(cacheDir, { recursive: true })
    const zipPath = path.join(cacheDir, 'modpack.zip')

    onProgress({ phase: 'download', item: 'Tải modpack', percent: 0, log: 'Đang tải file modpack...' })
    await downloadFile(packUrl, zipPath, (p) => {
      const pc = p.total ? Math.round((p.downloaded / p.total) * 100) : 0
      onProgress({ phase: 'download', item: 'Tải modpack', percent: pc, downloaded: p.downloaded, total: p.total, speed: p.speed })
    }, getSignal('cfpack'))
    checkAbort()
    onProgress({ phase: 'download', item: 'Tải modpack', percent: 100, log: 'Đã tải xong modpack' })

    const { manifest, files, overridesDir, hasOverrides } = await readPackManifest(zipPath)
    if (!files.length) throw new Error('Modpack không có mod nào trong manifest.json')

    const stageDir = path.join(cacheDir, 'staging')
    fs.rmSync(stageDir, { recursive: true, force: true })
    fs.mkdirSync(stageDir, { recursive: true })
    const stagedPaths = []

    onProgress({ phase: 'mods', item: 'Tải mods', percent: 0, log: `Đang lấy link tải ${files.length} mod...` })
    const urls = await mapLimit(files, 6, async (f) => {
      try {
        const url = await getDownloadUrl(f.projectID, f.fileID, 3)
        const size = await httpHead(url)
        return { file: f, url, size }
      } catch {
        return { file: f, url: null, size: 0 }
      }
    })
    const failedLinks = urls.filter(u => !u.url)
    if (failedLinks.length) throw new Error(`Không lấy được link tải cho ${failedLinks.length}/${files.length} mod. Không cài đặt gói chưa đầy đủ.`)
    const okMods = urls
    checkAbort()

    const totalBytes = okMods.reduce((s, u) => s + u.size, 0)
    let doneBytes = 0
    let doneCount = 0
    const fileBytes = new Map()
    const emitMods = () => {
      const pc = totalBytes ? Math.round((doneBytes / totalBytes) * 100) : (doneCount / okMods.length) * 100
      onProgress({
        phase: 'mods', item: 'Tải mods', percent: Math.max(0, Math.min(100, pc)),
        downloaded: doneBytes, total: totalBytes,
        done: doneCount, totalFiles: okMods.length,
        log: `Đang tải mods (${doneCount}/${okMods.length})...`,
      })
    }
    onProgress({ phase: 'mods', item: 'Tải mods', percent: 0, log: `Đang tải ${okMods.length} mods (8 file song song)...` })
    await mapLimit(okMods, 8, async (u) => {
      checkAbort()
      const fileName = path.basename(String(u.file.fileName || `mod-${u.file.fileID}.jar`))
      if (!fileName || fileName === '.' || fileName === '..') throw new Error(`Tên tệp mod không hợp lệ: ${u.file.fileName}`)
      const rel = `mods/${fileName}`
      const dest = path.join(stageDir, ...rel.split('/'))
      fs.mkdirSync(path.dirname(dest), { recursive: true })
      await downloadFile(u.url, dest, (p) => {
        const prev = fileBytes.get(u.url) || 0
        if (p.downloaded > prev) {
          fileBytes.set(u.url, p.downloaded)
          doneBytes += p.downloaded - prev
        }
        emitMods()
      }, getSignal('cfpack'))
      if (u.size > 0 && fs.statSync(dest).size !== u.size) throw new Error(`Kích thước mod không khớp: ${fileName}`)
      stagedPaths.push(rel)
      const last = fileBytes.get(u.url) || 0
      if (u.size > last) {
        fileBytes.set(u.url, u.size)
        doneBytes += u.size - last
      }
      doneCount++
      emitMods()
    })
    onProgress({ phase: 'mods', item: 'Tải mods', percent: 100, log: `Đã tải xong ${okMods.length} mods` })
    checkAbort()

    if (hasOverrides) {
      onProgress({ phase: 'extract', item: 'Cài đặt dữ liệu', percent: 0, log: 'Đang cài dữ liệu modpack...' })
      const overridePaths = collectSafeOverrides(zipPath, overridesDir, stageDir)
      stagedPaths.push(...overridePaths)
      onProgress({ phase: 'extract', item: 'Cài đặt dữ liệu', percent: 100, log: 'Đã cài xong dữ liệu modpack' })
    } else {
      onProgress({ phase: 'extract', item: 'Cài đặt dữ liệu', percent: 100, log: 'Modpack không có thư mục dữ liệu' })
    }
    checkAbort()

    const uniquePaths = [...new Set(stagedPaths)]
    if (uniquePaths.length !== stagedPaths.length) throw new Error('Modpack chứa nhiều tệp trùng đường dẫn; từ chối cài đặt để tránh ghi đè ngoài ý muốn.')
    onProgress({ phase: 'apply', item: 'Áp dụng modpack', percent: 0, log: 'Đang xác minh và áp dụng các tệp modpack...' })
    applyManagedFiles(instancePath, stageDir, uniquePaths, String(latest.fileId))
    onProgress({ phase: 'apply', item: 'Áp dụng modpack', percent: 100, log: 'Đã áp dụng các tệp an toàn; dữ liệu người chơi được giữ nguyên.' })
    checkAbort()

    fs.writeFileSync(packVersionFilePath(instancePath), String(latest.fileId), 'utf8')
    synced = true
    onProgress({ phase: 'done', item: 'Hoàn tất', percent: 100, log: `Đã cài modpack ${latest.fileName}` })
    return { ok: true, version: latest.fileName, fileId: latest.fileId, modsCount: okMods.length }
  } catch (err) {
    if (err?.aborted) {
      const action = getAction('cfpack')
      if (action === 'cancel') {
        onProgress({ phase: 'cancelled', item: 'Đã hủy', percent: 0, log: 'Đã hủy tải modpack.' })
        return { ok: false, cancelled: true }
      }
      onProgress({ phase: 'paused', item: 'Tạm dừng', percent: 0, log: 'Đã tạm dừng tải modpack.' })
      return { ok: false, paused: true }
    }
    throw err
  } finally {
    endOp('cfpack')
    if (cacheDir && synced) {
      try { fs.rmSync(cacheDir, { recursive: true, force: true }) } catch {}
    }
  }
}

module.exports = { checkCfPack, runCfPackInstall, getLatestPackFile, safePackPath, applyManagedFiles, readPackManifest, collectSafeOverrides }

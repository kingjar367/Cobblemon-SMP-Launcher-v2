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
const crypto = require('crypto')

const AdmZip = require('adm-zip')

const { downloadFile } = require('./dataSync.cjs')
const { PACK_GITHUB_REPOSITORY, PACK_GITHUB_ASSET_PREFIX } = require('./launcherConfig.cjs')
const GITHUB_API = 'https://api.github.com'
const GITHUB_TOKEN = process.env.GITHUB_TOKEN || process.env.GH_TOKEN || ''
const USER_AGENT = 'CobblemonSMP-Launcher'
const CF_API_BASE = 'https://api.curseforge.com/v1'
const CF_PROXY_BASE = 'https://api.curse.tools/v1/cf'
const CF_API_KEY = process.env.CF_API_KEY || ''

function packVersionFilePath(instancePath) {
  return path.join(instancePath, '.cobblemon-smp-pack-version')
}

function githubJson(url) {
  return new Promise((resolve, reject) => {
    const headers = { 'User-Agent': USER_AGENT, Accept: 'application/vnd.github+json', 'X-GitHub-Api-Version': '2022-11-28' }
    if (GITHUB_TOKEN) headers.Authorization = `Bearer ${GITHUB_TOKEN}`
    const req = https.get(url, { headers }, res => {
      let body = ''
      res.on('data', chunk => { body += chunk })
      res.on('end', () => {
        if (res.statusCode === 404) return reject(new Error('Không tìm thấy GitHub Release công khai. Hãy kiểm tra repository có public hay không và đã có ít nhất một Release được Publish chưa.'))
        if (res.statusCode !== 200) return reject(new Error(`GitHub API HTTP ${res.statusCode}: ${body.slice(0, 240)}`))
        try { resolve(JSON.parse(body)) } catch (error) { reject(error) }
      })
    })
    req.on('error', reject)
    req.setTimeout(20000, () => req.destroy(new Error('GitHub API timeout')))
  })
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

async function getLatestPackFile() {
  if (!PACK_GITHUB_REPOSITORY || !/^[\w.-]+\/[\w.-]+$/.test(PACK_GITHUB_REPOSITORY)) {
    throw new Error('Chưa cấu hình GitHub repository phân phối modpack hợp lệ.')
  }
  const releases = await githubJson(`${GITHUB_API}/repos/${PACK_GITHUB_REPOSITORY}/releases?per_page=100`)
  const prefixes = [...new Set([PACK_GITHUB_ASSET_PREFIX, 'Cobblemon SMP-'].filter(Boolean))]
  const release = releases.find(item => !item.draft && !item.prerelease && (item.assets || []).some(asset => prefixes.some(prefix => asset.name.startsWith(prefix)) && asset.name.toLowerCase().endsWith('.zip')))
  if (!release) throw new Error('GitHub chưa có stable Release chứa ZIP modpack Cobblemon SMP.')
  const asset = (release.assets || []).find(item => prefixes.some(prefix => item.name.startsWith(prefix)) && item.name.toLowerCase().endsWith('.zip'))
  if (!asset) throw new Error(`Release ${release.tag_name} không có ZIP modpack theo một trong các tiền tố: ${prefixes.join(', ')}`)
  const digest = String(asset.digest || '')
  if (!/^sha256:[a-f0-9]{64}$/i.test(digest)) throw new Error('GitHub Release asset chưa có SHA-256 hợp lệ. Hãy tạo lại release asset hoặc cập nhật launcher sau khi có checksum.')
  return { fileId: String(asset.id), fileName: asset.name, tag: release.tag_name, downloadUrl: asset.browser_download_url, sha256: digest.slice(7).toLowerCase(), size: asset.size }
}

// CurseForge is still used only to resolve dependencies listed in manifest.json.
function apiFetch(urlPath, retries = 5) {
  return new Promise((resolve, reject) => {
    if (!CF_API_KEY) return reject(new Error('Thiếu CurseForge API key'))
    const req = https.get(CF_API_BASE + urlPath, { headers: { 'x-api-key': CF_API_KEY, Accept: 'application/json', 'User-Agent': USER_AGENT } }, res => {
      let body = ''
      res.on('data', chunk => { body += chunk })
      res.on('end', () => {
        if ([403, 429].includes(res.statusCode) || res.statusCode >= 500) {
          if (retries > 0) return setTimeout(() => apiFetch(urlPath, retries - 1).then(resolve).catch(reject), Math.min(10000, 500 * (2 ** (5 - retries))))
        }
        if (res.statusCode !== 200) return reject(new Error(`CurseForge API HTTP ${res.statusCode}`))
        try { resolve(JSON.parse(body).data) } catch (error) { reject(error) }
      })
    })
    req.on('error', error => {
      if (retries > 0) return setTimeout(() => apiFetch(urlPath, retries - 1).then(resolve).catch(reject), 1000)
      reject(error)
    })
  })
}

function httpGetFollow(url, retries = 3) {
  return new Promise((resolve, reject) => {
    https.get(url, { headers: { 'User-Agent': USER_AGENT } }, res => {
      if (res.statusCode >= 300 && res.statusCode < 400 && res.headers.location) {
        res.resume()
        return httpGetFollow(new URL(res.headers.location, url).toString(), retries).then(resolve).catch(reject)
      }
      let body = ''
      res.on('data', chunk => { body += chunk })
      res.on('end', () => {
        if ([403, 429].includes(res.statusCode) || res.statusCode >= 500) {
          if (retries > 0) return setTimeout(() => httpGetFollow(url, retries - 1).then(resolve).catch(reject), 500 * (2 ** (3 - retries)))
        }
        res.statusCode === 200 ? resolve(body) : reject(new Error(`HTTP ${res.statusCode}: ${url}`))
      })
    }).on('error', error => {
      if (retries > 0) return setTimeout(() => httpGetFollow(url, retries - 1).then(resolve).catch(reject), 1000)
      reject(error)
    })
  })
}

async function getDownloadUrl(modId, fileId) {
  const urlPath = `/mods/${modId}/files/${fileId}/download-url`
  try { return JSON.parse(await httpGetFollow(CF_PROXY_BASE + urlPath)).data } catch {}
  if (CF_API_KEY) return apiFetch(urlPath)
  throw new Error(`Không lấy được link dependency CurseForge ${modId}/${fileId}`)
}

function httpHead(url, retries = 3) {
  return new Promise((resolve, reject) => {
    const req = https.request(url, { method: 'HEAD', headers: { 'User-Agent': USER_AGENT } }, res => {
      res.resume()
      if (res.statusCode >= 300 && res.statusCode < 400 && res.headers.location) return resolve(httpHead(new URL(res.headers.location, url).toString(), retries))
      if ([403, 429].includes(res.statusCode) || res.statusCode >= 500) {
        if (retries > 0) return setTimeout(() => httpHead(url, retries - 1).then(resolve).catch(reject), 500 * (2 ** (3 - retries)))
      }
      if (res.statusCode !== 200) return reject(new Error(`HTTP ${res.statusCode}: ${url}`))
      resolve(Number.parseInt(res.headers['content-length'] || '0', 10) || 0)
    })
    req.on('error', error => {
      if (retries > 0) return setTimeout(() => httpHead(url, retries - 1).then(resolve).catch(reject), 1000)
      reject(error)
    })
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
    const versionPath = packVersionFilePath(profile.instancePath)
    const legacyVersionPath = path.join(profile.instancePath, '.cfpack-version')
    const local = fs.existsSync(versionPath)
      ? fs.readFileSync(versionPath, 'utf8').trim()
      : fs.existsSync(legacyVersionPath) ? fs.readFileSync(legacyVersionPath, 'utf8').trim() : null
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
    return {
      ok: true,
      installed: !!local,
      hasUpdate: local !== latest.fileId && local !== latest.tag,
      local: local || null,
      latest: `${latest.tag} — ${latest.fileName}`,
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
    onProgress({ phase: 'check', item: 'Kiểm tra cập nhật', percent: 0, log: 'Đang kiểm tra GitHub Releases...' })
    const latest = await getLatestPackFile()
    const packUrl = latest.downloadUrl
    onProgress({ phase: 'check', item: 'Kiểm tra cập nhật', percent: 100, log: `Có bản modpack mới: ${latest.tag} (${latest.fileName})` })
    checkAbort()

    // The Cobblemon SMP profile is intentionally disposable on every pack
    // update. Remove the complete instance before downloading the new archive;
    // player-added files and personal settings inside this folder are not kept.
    const resolvedInstance = path.resolve(instancePath)
    if (path.basename(resolvedInstance).toLowerCase() !== 'cobblemon-smp'
      || path.basename(path.dirname(resolvedInstance)).toLowerCase() !== 'instances') {
      throw new Error('Từ chối xóa instance: đường dẫn không phải instances/cobblemon-smp.')
    }
    if (fs.existsSync(resolvedInstance) && fs.lstatSync(resolvedInstance).isSymbolicLink()) {
      throw new Error('Từ chối xóa instance vì đường dẫn là symbolic link.')
    }
    onProgress({ phase: 'apply', item: 'Làm sạch Modpack', percent: 0, log: 'Đã phát hiện bản mới — đang xóa toàn bộ thư mục Minecraft cũ...' })
    fs.rmSync(resolvedInstance, { recursive: true, force: true })
    fs.mkdirSync(resolvedInstance, { recursive: true })
    onProgress({ phase: 'apply', item: 'Làm sạch Modpack', percent: 100, log: 'Đã xóa sạch instance cũ. Bắt đầu tải Modpack mới...' })

    cacheDir = packCacheDir(instancePath, latest.fileId)
    fs.mkdirSync(cacheDir, { recursive: true })
    const zipPath = path.join(cacheDir, 'modpack.zip')

    onProgress({ phase: 'download', item: 'Tải modpack', percent: 0, log: 'Đang tải file modpack...' })
    await downloadFile(packUrl, zipPath, (p) => {
      const pc = p.total ? Math.round((p.downloaded / p.total) * 100) : 0
      onProgress({ phase: 'download', item: 'Tải modpack', percent: pc, downloaded: p.downloaded, total: p.total, speed: p.speed })
    }, getSignal('cfpack'))
    checkAbort()
    const downloadedHash = sha256File(zipPath)
    if (downloadedHash !== latest.sha256) throw new Error('SHA-256 của ZIP tải từ GitHub không khớp checksum Release. Đã từ chối cài đặt.')
    if (latest.size > 0 && fs.statSync(zipPath).size !== latest.size) throw new Error('Dung lượng ZIP tải về không khớp GitHub Release.')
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
    applyManagedFiles(instancePath, stageDir, uniquePaths, latest.tag)
    onProgress({ phase: 'apply', item: 'Áp dụng modpack', percent: 100, log: 'Đã áp dụng các tệp an toàn; dữ liệu người chơi được giữ nguyên.' })
    checkAbort()

    fs.writeFileSync(packVersionFilePath(instancePath), latest.tag, 'utf8')
    synced = true
    onProgress({ phase: 'done', item: 'Hoàn tất', percent: 100, log: `Đã cài modpack ${latest.fileName}` })
    return { ok: true, version: latest.tag, fileId: latest.fileId, modsCount: okMods.length }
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

'use strict'

const fs = require('fs')
const path = require('path')

const OPTIONS_BACKUP_FILE = 'options.txt.cobblemonsmpbackup'

function optionsBackupPath(instancePath) {
  return path.join(instancePath, OPTIONS_BACKUP_FILE)
}

function updateOptionsBackup(instancePath) {
  const source = path.join(instancePath, 'options.txt')
  if (!fs.existsSync(source)) return { ok: false, error: 'no_options' }
  try {
    fs.copyFileSync(source, optionsBackupPath(instancePath))
    return { ok: true }
  } catch (error) {
    return { ok: false, error: error.message }
  }
}

function optionsBackupInfo(instancePath) {
  return {
    backupExists: fs.existsSync(optionsBackupPath(instancePath)),
    optionsExists: fs.existsSync(path.join(instancePath, 'options.txt')),
  }
}

module.exports = { updateOptionsBackup, optionsBackupInfo }

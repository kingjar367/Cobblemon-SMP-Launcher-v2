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








const { rcedit } = require('rcedit')
const path   = require('path')
const fs     = require('fs')

const electronExe = path.join(__dirname, '../node_modules/electron/dist/electron.exe')
const iconFile    = path.join(__dirname, '../public/icon.ico')

if (!fs.existsSync(electronExe)) {
  console.error('❌  electron.exe not found:', electronExe)
  process.exit(1)
}
if (!fs.existsSync(iconFile)) {
  console.error('❌  icon.ico not found:', iconFile)
  process.exit(1)
}

console.log('🔧  Patching electron.exe with Cobblemon SMP icon...')

rcedit(electronExe, {
  icon: iconFile,
  'version-string': {
    ProductName:     'Cobblemon SMP Launcher',
    FileDescription: 'Cobblemon SMP Launcher',
    CompanyName:     'Cobblemon SMP',
    LegalCopyright:  '© 2026 Cobblemon SMP',
    InternalName:    'Cobblemon SMP Launcher',
    OriginalFilename: 'Cobblemon SMP Launcher.exe',
  },
  'file-version':    '1.0.0.0',
  'product-version': '1.0.0.0',
}, (err) => {
  if (err) {
    console.error('❌  Failed to patch:', err.message)
    process.exit(1)
  }
  console.log('✅  electron.exe patched successfully!')
  console.log('    Restart the app to see the new icon in Task Manager.')
})

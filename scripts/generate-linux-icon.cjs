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




const fs = require('fs')
const path = require('path')

const input = path.join(__dirname, '../martian_512x.png')
const output = path.join(__dirname, '../public/icon.png')

if (!fs.existsSync(input)) {
  console.error(`❌  Not found: ${input}`)
  process.exit(1)
}

fs.copyFileSync(input, output)
console.log(`✅  icon.png → ${output}  (512x512)`)

const CHANNELS = [
  { id: '1529468998482264115', category: 'Thông báo' },
  { id: '1554114432701833246', category: 'Cập nhật máy chủ' },
  { id: '1584957133751844864', category: 'Cập nhật cửa hàng' },
  { id: '1537046771442786355', category: 'Sự kiện' },
]

const token = process.env.DISCORD_BOT_TOKEN
if (!token) throw new Error('Missing DISCORD_BOT_TOKEN repository secret')

function safeHttps(value) {
  try {
    const url = new URL(value)
    return url.protocol === 'https:' ? url.href : null
  } catch {
    return null
  }
}

async function getMessages(channel) {
  const response = await fetch(`https://discord.com/api/v10/channels/${channel.id}/messages?limit=50`, {
    headers: { Authorization: `Bot ${token}`, 'User-Agent': 'CobblemonSMP-NewsSync/1.0' },
    signal: AbortSignal.timeout(15000),
  })

  if (!response.ok) {
    const detail = response.status === 403
      ? 'Bot lacks View Channel or Read Message History permission'
      : response.status === 404
        ? 'Channel not found (check channel ID and bot visibility)'
        : `Discord API returned HTTP ${response.status}`
    throw new Error(`${channel.category} (${channel.id}): ${detail}`)
  }

  const messages = await response.json()
  return messages.map(message => ({
    id: message.id,
    channelId: channel.id,
    category: channel.category,
    author: String(message.author?.global_name || message.author?.username || 'Thành viên').slice(0, 80),
    content: String(message.content || '').slice(0, 12000),
    timestamp: message.timestamp,
    editedTimestamp: message.edited_timestamp || null,
    attachments: (message.attachments || []).slice(0, 8).map(item => ({
      name: String(item.filename || 'Tệp đính kèm').slice(0, 160),
      url: safeHttps(item.url),
      contentType: String(item.content_type || '').slice(0, 100),
    })).filter(item => item.url),
    embeds: (message.embeds || []).slice(0, 4).map(embed => ({
      title: String(embed.title || '').slice(0, 200),
      description: String(embed.description || '').slice(0, 2000),
      url: safeHttps(embed.url),
      image: safeHttps(embed.image?.url),
    })),
  })).filter(message => message.content || message.attachments.length || message.embeds.length)
}

const posts = []
const syncedChannels = []
const failedChannels = []

for (const channel of CHANNELS) {
  try {
    posts.push(...await getMessages(channel))
    syncedChannels.push(channel)
  } catch (error) {
    const message = error instanceof Error ? error.message : String(error)
    failedChannels.push({ id: channel.id, category: channel.category, error: message })
    console.error(`[WARN] Skipping Discord channel: ${message}`)
  }
}

if (syncedChannels.length === 0) {
  throw new Error('All Discord channels failed; refusing to overwrite the last good news snapshot')
}

posts.sort((a, b) => Date.parse(b.timestamp) - Date.parse(a.timestamp))

const payload = {
  schemaVersion: 1,
  generatedAt: new Date().toISOString(),
  source: 'Discord',
  channels: CHANNELS,
  syncedChannels,
  failedChannels,
  posts: posts.slice(0, 160),
}

process.stdout.write(`${JSON.stringify(payload, null, 2)}\\n`)

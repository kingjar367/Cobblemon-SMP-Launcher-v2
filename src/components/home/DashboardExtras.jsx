import { useEffect, useMemo, useState } from 'react'
import { ArrowSquareOut, Newspaper, Sparkle, ArrowClockwise } from '@phosphor-icons/react'

const NEWS_URL = 'https://raw.githubusercontent.com/kingjar367/Cobblemon-SMP-Launcher-v2/main/public/discord-news.json'
const FEATURED_POKEMON = ['eevee', 'lucario', 'gardevoir']
const NEWS_CATEGORIES = ['Tất cả', 'Thông báo', 'Cập nhật máy chủ', 'Cập nhật cửa hàng', 'Sự kiện']

function formatNewsDate(value) {
  const date = new Date(value)
  if (Number.isNaN(date.getTime())) return 'Không rõ thời gian'
  return new Intl.DateTimeFormat('vi-VN', { dateStyle: 'short', timeStyle: 'short' }).format(date)
}

export default function DashboardExtras({ serverStatus }) {
  const [pokemon, setPokemon] = useState([])
  const [pokemonState, setPokemonState] = useState('loading')
  const [pokemonRetry, setPokemonRetry] = useState(0)
  const [news, setNews] = useState([])
  const [newsState, setNewsState] = useState('loading')
  const [newsCategory, setNewsCategory] = useState('Tất cả')
  const [newsRefresh, setNewsRefresh] = useState(0)

  useEffect(() => {
    const controller = new AbortController()
    let timedOut = false
    const timeout = setTimeout(() => { timedOut = true; controller.abort() }, 12000)
    Promise.all(FEATURED_POKEMON.map(name =>
      fetch(`https://pokeapi.co/api/v2/pokemon/${name}`, { signal: controller.signal })
        .then(response => {
          if (!response.ok) throw new Error(`PokéAPI ${response.status}`)
          return response.json()
        })
    )).then(data => {
      setPokemon(data.map(item => ({
        id: item.id,
        name: item.name.charAt(0).toUpperCase() + item.name.slice(1),
        image: item.sprites?.other?.['official-artwork']?.front_default || item.sprites?.front_default,
        types: item.types.map(entry => entry.type.name),
      })))
      setPokemonState('ready')
    }).catch(error => {
      if (error.name !== 'AbortError' || timedOut) setPokemonState('error')
    })

    return () => { clearTimeout(timeout); controller.abort() }
  }, [pokemonRetry])

  useEffect(() => {
    let active = true
    let controller
    const loadNews = async () => {
      controller?.abort()
      controller = new AbortController()
      let timedOut = false
      const timeout = setTimeout(() => { timedOut = true; controller.abort() }, 12000)
      try {
        const response = await fetch(`${NEWS_URL}?t=${Date.now()}`, { cache: 'no-store', signal: controller.signal, headers: { Accept: 'application/json' } })
        if (!response.ok) throw new Error(`News feed HTTP ${response.status}`)
        const data = await response.json()
        if (!Array.isArray(data.posts)) throw new Error('News feed format không hợp lệ')
        if (active) {
          setNews(data.posts.filter(post => post && typeof post.id === 'string' && typeof post.category === 'string' && typeof post.content === 'string' && typeof post.timestamp === 'string').slice(0, 160))
          setNewsState('ready')
        }
      } catch (error) {
        if (active && (error.name !== 'AbortError' || timedOut)) setNewsState('error')
      } finally {
        clearTimeout(timeout)
      }
    }
    loadNews()
    const timer = setInterval(loadNews, 60000)
    return () => { active = false; controller?.abort(); clearInterval(timer) }
  }, [newsRefresh])

  const online = serverStatus && !serverStatus.error
  const visibleNews = useMemo(() => (newsCategory === 'Tất cả' ? news : news.filter(post => post.category === newsCategory)).slice(0, 8), [news, newsCategory])

  return (
    <section className="grid grid-cols-1 xl:grid-cols-[minmax(0,1.15fr)_minmax(0,1fr)] gap-5 pb-5">
      <div className="rounded-2xl border border-amber-300/15 bg-[#101813]/75 backdrop-blur-md p-5 lg:p-6 min-w-0">
        <div className="flex items-center justify-between gap-3 mb-4">
          <div className="flex items-center gap-3">
            <div className="w-10 h-10 rounded-xl bg-amber-300/10 border border-amber-300/15 flex items-center justify-center text-amber-300"><Newspaper size={21} weight="duotone" /></div>
            <div><p className="text-[10px] uppercase tracking-[.18em] text-amber-200/60 font-bold">Tin máy chủ & modpack</p><h2 className="text-lg font-bold text-white">Bảng tin Cobblemon SMP</h2></div>
          </div>
          <button type="button" onClick={() => { setNewsState('loading'); setNewsRefresh(value => value + 1) }} className="text-xs text-amber-200/75 hover:text-amber-100 inline-flex items-center gap-1"><ArrowClockwise size={14} /> Làm mới</button>
        </div>

        <div className="rounded-xl bg-black/20 border border-white/5 p-3 mb-3 flex items-center justify-between gap-3">
          <div className="flex items-center gap-2 min-w-0">
            <span className={`w-2.5 h-2.5 rounded-full flex-shrink-0 ${online ? 'bg-emerald-400 shadow-[0_0_10px_rgba(52,211,153,.7)]' : 'bg-red-400'}`} />
            <div className="min-w-0"><p className="text-xs font-bold text-white">Trạng thái máy chủ</p><p className="text-[10px] text-white/45">{online ? 'Máy chủ đang phản hồi' : 'Chưa xác nhận được kết nối'}</p></div>
          </div>
          <div className="text-right flex-shrink-0"><p className="text-sm font-bold text-emerald-300">{online ? `${serverStatus.players}/${serverStatus.maxPlayers}` : '—'}</p><p className="text-[9px] text-white/35">người chơi</p></div>
        </div>

        <div className="flex flex-wrap gap-1.5 mb-3" role="tablist" aria-label="Phân mục bảng tin">
          {NEWS_CATEGORIES.map(category => <button key={category} type="button" role="tab" aria-selected={newsCategory === category} onClick={() => setNewsCategory(category)} className={`rounded-lg px-2.5 py-1.5 text-[10px] font-semibold border transition-colors ${newsCategory === category ? 'border-amber-300/35 bg-amber-300/15 text-amber-100' : 'border-white/8 bg-white/[.025] text-white/45 hover:text-white/75 hover:bg-white/[.06]'}`}>{category}</button>)}
        </div>
        {newsState === 'loading' ? <p className="text-xs text-white/40 py-5">Đang đồng bộ thông báo từ Discord...</p> : newsState === 'error' ? (
          <div className="rounded-xl border border-amber-300/15 bg-amber-300/[.04] p-4"><p className="text-sm font-semibold text-white/75">Chưa kết nối được bảng tin Discord</p><p className="text-xs text-white/40 mt-1">Nguồn tin chưa được xuất bản hoặc đang tạm thời không truy cập được. Launcher sẽ tự thử lại sau.</p></div>
        ) : visibleNews.length === 0 ? <div className="rounded-xl border border-dashed border-white/10 bg-white/[.02] p-4"><p className="text-sm font-semibold text-white/70">Chưa có bài đăng trong mục này</p><p className="text-xs text-white/40 mt-1">Các thông báo mới từ Discord sẽ tự động xuất hiện tại đây.</p></div> : (
          <div className="flex flex-col gap-2 max-h-[420px] overflow-y-auto pr-1">
            {visibleNews.map(post => <article key={`${post.channelId}-${post.id}`} className="rounded-xl border border-white/7 bg-white/[.025] p-3">
              <div className="flex items-center justify-between gap-3"><span className="rounded-md border border-amber-300/20 bg-amber-300/[.07] px-2 py-1 text-[9px] font-bold text-amber-200">{post.category}</span><time className="text-[10px] text-white/35 flex-shrink-0">{formatNewsDate(post.timestamp)}</time></div>
              <p className="text-[11px] text-white/35 mt-2">{post.author || 'Cobblemon SMP'}</p>
              {post.content && <p className="text-xs text-white/75 leading-relaxed mt-1 whitespace-pre-wrap break-words select-text">{post.content}</p>}
              {(post.embeds || []).map((embed, index) => <div key={`${post.id}-embed-${index}`} className="mt-2 rounded-lg border-l-2 border-amber-300/50 bg-black/20 p-2">
                {embed.title && <p className="text-xs font-bold text-white/80">{embed.title}</p>}
                {embed.description && <p className="text-[11px] text-white/55 mt-1 whitespace-pre-wrap break-words">{embed.description}</p>}
                {embed.url && <a href={embed.url} target="_blank" rel="noreferrer" className="text-[10px] text-amber-200 hover:underline mt-1 inline-block">Mở liên kết <ArrowSquareOut size={10} className="inline" /></a>}
                {embed.image && <img src={embed.image} alt="Ảnh đính kèm thông báo" loading="lazy" className="mt-2 max-h-44 max-w-full rounded-lg object-contain" />}
              </div>)}
              {(post.attachments || []).map((attachment, index) => <a key={`${post.id}-file-${index}`} href={attachment.url} target="_blank" rel="noreferrer" className="mt-2 inline-flex items-center gap-2 text-[10px] text-emerald-200 hover:underline"><ArrowSquareOut size={11} /> {attachment.name || 'Tệp đính kèm'}</a>)}
            </article>)}
          </div>
        )}
        <div className="flex items-center justify-between gap-2 mt-3 pt-3 border-t border-white/7"><span className="text-[9px] text-white/30">Đồng bộ tự động mỗi 60 giây · Nguồn Discord</span><a href="https://github.com/kingjar367/Cobblemon-SMP-Launcher-v2/releases" target="_blank" rel="noreferrer" className="text-[10px] text-amber-200/65 hover:text-amber-100 inline-flex items-center gap-1">Release modpack <ArrowSquareOut size={11} /></a></div>
      </div>

      <div className="rounded-2xl border border-emerald-300/10 bg-[#0b1918]/75 backdrop-blur-md p-5 lg:p-6 min-w-0">
        <div className="flex items-center gap-3 mb-4">
          <div className="w-10 h-10 rounded-xl bg-emerald-300/10 border border-emerald-300/15 flex items-center justify-center text-emerald-300"><Sparkle size={21} weight="duotone" /></div>
          <div><p className="text-[10px] uppercase tracking-[.18em] text-emerald-200/60 font-bold">Pokédex spotlight</p><h2 className="text-lg font-bold text-white">Pokémon nổi bật</h2></div>
        </div>
        {pokemonState === 'loading' ? (
          <p className="text-xs text-white/40 py-6">Đang tải dữ liệu Pokémon...</p>
        ) : pokemonState === 'error' ? (
          <div className="py-6 flex flex-col items-start gap-3"><p className="text-xs text-white/45">Không tải được dữ liệu Pokédex. Kiểm tra kết nối tới PokéAPI hoặc thử tải lại.</p><button type="button" onClick={() => { setPokemonState('loading'); setPokemonRetry(value => value + 1) }} className="rounded-lg border border-emerald-300/25 bg-emerald-300/10 px-3 py-2 text-xs font-semibold text-emerald-200 hover:bg-emerald-300/15">Thử tải lại</button></div>
        ) : (
          <div className="grid grid-cols-3 gap-2">
            {pokemon.map(item => (
              <a key={item.id} href={`https://www.pokemon.com/us/pokedex/${item.name.toLowerCase()}`} target="_blank" rel="noreferrer" className="group rounded-xl border border-white/7 bg-black/20 p-2 text-center hover:border-emerald-300/25 hover:bg-emerald-300/[.04] transition-all min-w-0">
                <div className="h-24 flex items-center justify-center"><img src={item.image} alt={item.name} loading="lazy" className="max-h-24 max-w-full object-contain drop-shadow-[0_8px_12px_rgba(0,0,0,.35)] group-hover:scale-110 transition-transform" /></div>
                <p className="text-xs font-bold text-white mt-1 truncate">{item.name}</p>
                <p className="text-[9px] text-white/40 mt-1 capitalize truncate">{item.types.join(' · ')}</p>
                <p className="text-[9px] text-emerald-200/50 mt-1">#{String(item.id).padStart(3, '0')}</p>
              </a>
            ))}
          </div>
        )}
        <div className="mt-4 pt-3 border-t border-white/7 flex items-center justify-between gap-2"><p className="text-[10px] text-white/35">Dữ liệu Pokémon từ PokéAPI</p><a href="https://pokeapi.co/" target="_blank" rel="noreferrer" className="text-[10px] text-emerald-200/60 hover:text-emerald-100 inline-flex items-center gap-1">Nguồn dữ liệu <ArrowSquareOut size={11} /></a></div>
      </div>
    </section>
  )
}

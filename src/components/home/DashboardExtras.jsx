import { useEffect, useState } from 'react'
import { ArrowSquareOut, Newspaper, ClockCounterClockwise, Sparkle } from '@phosphor-icons/react'

const RELEASES_URL = 'https://api.github.com/repos/kingjar367/Cobblemon-SMP-Launcher-v2/releases?per_page=4'
const FEATURED_POKEMON = ['eevee', 'lucario', 'gardevoir']

function formatDate(value) {
  if (!value) return 'Không rõ ngày'
  return new Intl.DateTimeFormat('vi-VN', { day: '2-digit', month: '2-digit', year: 'numeric' }).format(new Date(value))
}

function cleanReleaseNotes(value = '') {
  return value
    .replace(/^#+\s*/gm, '')
    .replace(/!\[[^\]]*\]\([^)]*\)/g, '')
    .replace(/\[([^\]]+)\]\([^)]*\)/g, '$1')
    .replace(/[*_`>#]/g, '')
    .replace(/\r/g, '')
    .trim()
    .slice(0, 190)
}

export default function DashboardExtras({ serverStatus }) {
  const [releases, setReleases] = useState([])
  const [releaseState, setReleaseState] = useState('loading')
  const [pokemon, setPokemon] = useState([])
  const [pokemonState, setPokemonState] = useState('loading')
  const [pokemonRetry, setPokemonRetry] = useState(0)

  useEffect(() => {
    const controller = new AbortController()
    fetch(RELEASES_URL, { headers: { Accept: 'application/vnd.github+json' }, signal: controller.signal })
      .then(response => {
        if (!response.ok) throw new Error(`GitHub API ${response.status}`)
        return response.json()
      })
      .then(data => {
        setReleases(Array.isArray(data) ? data.filter(item => !item.draft).slice(0, 4) : [])
        setReleaseState('ready')
      })
      .catch(error => {
        if (error.name !== 'AbortError') setReleaseState('error')
      })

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
      if (error.name !== 'AbortError') setPokemonState('error')
    })

    return () => controller.abort()
  }, [pokemonRetry])

  const online = serverStatus && !serverStatus.error

  return (
    <section className="grid grid-cols-1 xl:grid-cols-[minmax(0,1.15fr)_minmax(0,1fr)] gap-5 pb-5">
      <div className="rounded-2xl border border-amber-300/15 bg-[#101813]/75 backdrop-blur-md p-5 lg:p-6 min-w-0">
        <div className="flex items-center justify-between gap-3 mb-4">
          <div className="flex items-center gap-3">
            <div className="w-10 h-10 rounded-xl bg-amber-300/10 border border-amber-300/15 flex items-center justify-center text-amber-300"><Newspaper size={21} weight="duotone" /></div>
            <div><p className="text-[10px] uppercase tracking-[.18em] text-amber-200/60 font-bold">Tin máy chủ & modpack</p><h2 className="text-lg font-bold text-white">Bảng tin Cobblemon SMP</h2></div>
          </div>
          <a href="https://github.com/kingjar367/Cobblemon-SMP-Launcher-v2/releases" target="_blank" rel="noreferrer" className="text-xs text-amber-200/75 hover:text-amber-100 inline-flex items-center gap-1">Tất cả bản phát hành <ArrowSquareOut size={13} /></a>
        </div>

        <div className="rounded-xl bg-black/20 border border-white/5 p-3 mb-3 flex items-center justify-between gap-3">
          <div className="flex items-center gap-2 min-w-0">
            <span className={`w-2.5 h-2.5 rounded-full flex-shrink-0 ${online ? 'bg-emerald-400 shadow-[0_0_10px_rgba(52,211,153,.7)]' : 'bg-red-400'}`} />
            <div className="min-w-0"><p className="text-xs font-bold text-white">Trạng thái máy chủ</p><p className="text-[10px] text-white/45">{online ? 'Máy chủ đang phản hồi' : 'Chưa xác nhận được kết nối'}</p></div>
          </div>
          <div className="text-right flex-shrink-0"><p className="text-sm font-bold text-emerald-300">{online ? `${serverStatus.players}/${serverStatus.maxPlayers}` : '—'}</p><p className="text-[9px] text-white/35">người chơi</p></div>
        </div>

        <div className="flex items-center gap-2 mb-3 text-white/65"><ClockCounterClockwise size={16} /><span className="text-xs font-bold">Lịch sử phát hành modpack</span></div>
        {releaseState === 'loading' ? (
          <p className="text-xs text-white/40 py-4">Đang tải dữ liệu phát hành từ GitHub...</p>
        ) : releaseState === 'error' ? (
          <p className="text-xs text-white/45 py-4">Không thể tải lịch sử phát hành. Kiểm tra kết nối mạng hoặc mở GitHub để xem trực tiếp.</p>
        ) : releases.length === 0 ? (
          <div className="rounded-xl border border-dashed border-white/10 bg-white/[.02] p-4"><p className="text-sm font-semibold text-white/70">Chưa có bản phát hành công khai</p><p className="text-xs text-white/40 mt-1">Khi có release modpack trên GitHub, phiên bản và ghi chú cập nhật sẽ tự xuất hiện tại đây.</p></div>
        ) : (
          <div className="flex flex-col gap-2">
            {releases.map(release => (
              <a key={release.id} href={release.html_url} target="_blank" rel="noreferrer" className="rounded-xl border border-white/7 bg-white/[.025] hover:bg-white/[.055] p-3 transition-colors block">
                <div className="flex items-center justify-between gap-3"><span className="text-sm font-bold text-amber-200">{release.name || release.tag_name}</span><span className="text-[10px] text-white/35 flex-shrink-0">{formatDate(release.published_at)}</span></div>
                <p className="text-xs text-white/50 mt-1 leading-relaxed">{cleanReleaseNotes(release.body) || 'Không có ghi chú cho bản phát hành này.'}</p>
              </a>
            ))}
          </div>
        )}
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

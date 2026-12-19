import { useEffect, useRef, useState } from 'react';
import { useNavigate } from 'react-router-dom';
import * as api from '@/services/api';
import type { DramaRankContent, DramaSummary } from '@/types';
import { readProgress, type DramaProgress } from './util';
import './drama.css';

// 列表状态放在模块里：从播放页返回时榜单、翻到的页、搜索结果都还在
type RankState = {
  contents: DramaRankContent[];
  content: string;
  board: string;
  items: DramaSummary[];
  hasMore: boolean;
  nextOffset: number;
  session: string;
};
let lastRank: RankState | null = null;
let lastSearch: { query: string; items: DramaSummary[]; hasMore: boolean; nextOffset: number } | null = null;

function DramaCard({ d }: { d: DramaSummary }) {
  const nav = useNavigate();
  const meta = [d.kind || d.categories[0], `${d.episodeCount}集`].filter(Boolean).join(' · ');
  return (
    <div className="book-card drama-card" onClick={() => nav(`/drama/${d.id}`, { state: { summary: d } })}>
      <div className="drama-cover">
        <img src={d.cover || undefined} alt={d.title} loading="lazy" onError={(e) => ((e.target as HTMLImageElement).style.visibility = 'hidden')} />
        {d.heat && <span className="drama-heat">{d.heat}</span>}
        {!d.vertical && <span className="drama-land">横屏</span>}
      </div>
      <div className="book-title" title={d.title}>{d.title}</div>
      <div className="book-author">{meta}</div>
    </div>
  );
}

function ContinueRow({ list }: { list: DramaProgress[] }) {
  const nav = useNavigate();
  if (!list.length) return null;
  return (
    <section className="drama-continue">
      <h2 className="section-title">继续看</h2>
      <div className="drama-continue-row">
        {list.slice(0, 8).map((p) => (
          <button key={p.id} className="drama-continue-item" onClick={() => nav(`/drama/${p.id}`)}>
            <img src={p.cover || undefined} alt="" />
            <span>
              <b title={p.title}>{p.title}</b>
              <small>看到第 {p.ep} 集{p.total ? ` / 共 ${p.total} 集` : ''}</small>
            </span>
          </button>
        ))}
      </div>
    </section>
  );
}

export default function Drama() {
  const [rank, setRank] = useState<RankState | null>(lastRank);
  const [loading, setLoading] = useState(false);
  const [error, setError] = useState('');
  const [query, setQuery] = useState(lastSearch?.query || '');
  const [search, setSearch] = useState(lastSearch);
  const [progress] = useState(readProgress);
  const req = useRef(0);

  useEffect(() => {
    lastRank = rank;
  }, [rank]);
  useEffect(() => {
    lastSearch = search;
  }, [search]);

  // 换大类或子榜：从第一页重新拉
  const loadRank = async (content: string, board: string, more?: RankState) => {
    const id = ++req.current;
    setLoading(true);
    setError('');
    try {
      const seen = more ? more.items.map((d) => d.id) : [];
      const page = await api.dramaRank(content, board, more?.nextOffset || 0, more?.session || '', seen);
      if (id !== req.current) return;
      const active = page.contents.find((c) => c.selected) || page.contents.find((c) => c.id === content);
      const picked = active?.boards.find((b) => b.selected)?.id || board;
      const have = new Set(seen);
      setRank({
        contents: page.contents.length ? page.contents : more?.contents || rank?.contents || [],
        content: active?.id || content,
        board: picked,
        items: more ? [...more.items, ...page.items.filter((d) => !have.has(d.id))] : page.items,
        hasMore: page.hasMore && page.items.length > 0,
        nextOffset: page.nextOffset,
        session: page.session,
      });
    } catch (e) {
      if (id === req.current) setError((e as Error).message);
    } finally {
      if (id === req.current) setLoading(false);
    }
  };

  useEffect(() => {
    if (!lastRank) loadRank('', '');
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, []);

  const doSearch = async (more?: boolean) => {
    const q = query.trim();
    if (!q) {
      setSearch(null);
      return;
    }
    const id = ++req.current;
    setLoading(true);
    setError('');
    try {
      const page = await api.dramaSearch(q, more && search ? search.nextOffset : 0);
      if (id !== req.current) return;
      const prev = more && search ? search.items : [];
      const have = new Set(prev.map((d) => d.id));
      setSearch({ query: q, items: [...prev, ...page.items.filter((d) => !have.has(d.id))], hasMore: page.hasMore, nextOffset: page.nextOffset });
    } catch (e) {
      if (id === req.current) setError((e as Error).message);
    } finally {
      if (id === req.current) setLoading(false);
    }
  };

  const content = rank?.contents.find((c) => c.id === rank.content);
  const items = search ? search.items : rank?.items || [];
  const hasMore = search ? search.hasMore : rank?.hasMore;

  return (
    <div className="drama-page">
      <header className="rank-hero">
        <h1 className="rank-title">短剧</h1>
      </header>

      <div className="search-bar">
        <input
          placeholder="搜短剧名、演员..."
          value={query}
          onChange={(e) => {
            setQuery(e.target.value);
            if (!e.target.value.trim()) setSearch(null);
          }}
          onKeyDown={(e) => e.key === 'Enter' && doSearch()}
        />
        <button onClick={() => doSearch()}>搜索</button>
      </div>

      {search ? (
        <div className="drama-search-head">
          <span>「{search.query}」的结果</span>
          <button onClick={() => { setSearch(null); setQuery(''); }}>返回榜单</button>
        </div>
      ) : (
        <>
          <ContinueRow list={progress} />
          {rank && rank.contents.length > 0 && (
            <nav className="rank-tabs">
              {rank.contents.map((c) => (
                <button key={c.id} className={`rank-tab${c.id === rank.content ? ' active' : ''}`} onClick={() => loadRank(c.id, '')}>
                  {c.name}
                </button>
              ))}
            </nav>
          )}
          {content && content.boards.length > 1 && (
            <div className="category-tabs">
              {content.boards.map((b) => (
                <button key={b.id} className={`category-tab${b.id === rank?.board ? ' active' : ''}`} onClick={() => loadRank(rank!.content, b.id)}>
                  {b.name}
                </button>
              ))}
            </div>
          )}
        </>
      )}

      {error && !items.length ? (
        <div className="empty-state"><p>{error}</p></div>
      ) : !items.length ? (
        loading ? <div className="loading">加载中...</div> : <div className="empty-state"><p>{search ? '没搜到相关短剧' : '暂时没有数据，请稍后再试'}</p></div>
      ) : (
        <>
          <div className="book-grid drama-grid">
            {items.map((d) => <DramaCard key={d.id} d={d} />)}
          </div>
          {hasMore && (
            <div className="load-more">
              <button
                className="btn-secondary"
                disabled={loading}
                onClick={() => (search ? doSearch(true) : rank && loadRank(rank.content, rank.board, rank))}
              >
                {loading ? '加载中...' : '加载更多'}
              </button>
            </div>
          )}
          {error && <div className="empty-state"><p>{error}</p></div>}
        </>
      )}
    </div>
  );
}

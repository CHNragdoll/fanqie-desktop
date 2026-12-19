import { useEffect, useRef, useState } from 'react';
import { useNavigate } from 'react-router-dom';
import * as api from '@/services/api';
import type { Book, RankBoardMeta } from '@/types';
import Channel, { CHANNELS, prefetchChannels } from './Channel';
import { readCountText } from './format';

type CategoryGroup = Awaited<ReturnType<typeof api.categories>>[number];

// 榜单页改版移植自贡献者 Linmord 的 fork：App 侧榜单 + 下划线 tab + 封面角标排名。
// App 榜单没有分类筛选，官网的分类阅读榜/新书榜保留为最后一个「分类」tab
const CATEGORY_TAB = 'category';
// 与官网排行页一致：2 阅读榜，1 新书榜
const RANK_MOLDS = [
  { id: '2', name: '阅读榜' },
  { id: '1', name: '新书榜' },
];

// 每个榜的结果按榜名存在本地，进页面、刷新页面直接恢复，不重新请求；
// 榜单服务端同一时段返回固定的一批，只有存了超过一小时才后台重拉一次
const BOARD_CACHE_KEY = 'fanqie.board.';
const BOARD_TTL = 60 * 60 * 1000;

// 返回首页时停在上次看的频道和榜；频道 0 是「推荐」，即原来的榜单页
let lastTab = 'recommend';
let lastChannel = 0;

type BoardData = { books: Book[]; desc: string; at: number };

function readBoardCache(id: string): BoardData | null {
  try {
    const raw = JSON.parse(localStorage.getItem(BOARD_CACHE_KEY + id) || 'null');
    if (!raw || !Array.isArray(raw.books) || raw.books.length === 0) return null;
    return { books: raw.books, desc: String(raw.desc || ''), at: Number(raw.at) || 0 };
  } catch {
    return null;
  }
}

function writeBoardCache(id: string, data: BoardData) {
  try {
    localStorage.setItem(BOARD_CACHE_KEY + id, JSON.stringify(data));
  } catch {
    /* 存不下就算了，只是少了秒开 */
  }
}

function RankItem({ book, no }: { book: Book; no: number }) {
  const nav = useNavigate();
  const meta = readCountText(book.readCount);
  return (
    <article className="rank-item" onClick={() => nav(`/book/${book.id}`)} title={book.title}>
      <div className="rank-cover">
        <img
          src={book.cover || undefined}
          alt={book.title}
          loading="lazy"
          onError={(e) => {
            (e.target as HTMLImageElement).style.visibility = 'hidden';
          }}
        />
        <span className={`rank-no${no <= 3 ? ' hot' : ''}`}>{no}</span>
      </div>
      <h3 className="rank-name">{book.title}</h3>
      <p className="rank-meta">
        <span className="rank-author">{book.author}</span>
        {meta && (
          <>
            <i className="rank-dot" />
            <span>{meta}</span>
          </>
        )}
      </p>
    </article>
  );
}

function RankSkeleton() {
  return (
    <div className="rank-grid">
      {Array.from({ length: 12 }).map((_, i) => (
        <div className="rank-item skeleton-item" key={i}>
          <div className="skeleton-cover" />
          <div className="skeleton-line" />
          <div className="skeleton-line short" />
        </div>
      ))}
    </div>
  );
}

function CategoryRanking({ rankId }: { rankId: string }) {
  const [books, setBooks] = useState<Book[]>([]);
  const [page, setPage] = useState(0);
  const [hasMore, setHasMore] = useState(false);
  const [loading, setLoading] = useState(true);

  useEffect(() => {
    let cancelled = false;
    setLoading(true);
    api.ranking(rankId, page).then((res) => {
      if (cancelled) return;
      setBooks((prev) => {
        if (page === 0) return res.books;
        const seen = new Set(prev.map((b) => b.id));
        return [...prev, ...res.books.filter((b) => !seen.has(b.id))];
      });
      setHasMore(res.hasMore);
      setLoading(false);
    });
    return () => { cancelled = true; };
  }, [rankId, page]);

  if (books.length === 0) {
    return loading ? <RankSkeleton /> : <div className="empty-state"><p>暂无内容，请稍后再试</p></div>;
  }
  return (
    <>
      <div className="rank-grid">
        {books.map((book, i) => <RankItem key={book.id} book={book} no={i + 1} />)}
      </div>
      {loading ? (
        <div className="loading">加载中...</div>
      ) : hasMore && (
        <div className="load-more">
          <button className="btn-secondary" onClick={() => setPage((p) => p + 1)}>加载更多</button>
        </div>
      )}
    </>
  );
}

function CategoryBrowser() {
  const [groups, setGroups] = useState<CategoryGroup[]>([]);
  const [gender, setGender] = useState('');
  const [mold, setMold] = useState(RANK_MOLDS[0].id);
  const [categoryId, setCategoryId] = useState('');

  useEffect(() => {
    api.categories().then((list) => {
      setGroups(list);
      if (list[0]) {
        setGender(list[0].id);
        setCategoryId(list[0].children[0]?.id || '');
      }
    });
  }, []);

  const group = groups.find((g) => g.id === gender);

  const selectGender = (id: string) => {
    setGender(id);
    setCategoryId(groups.find((g) => g.id === id)?.children[0]?.id || '');
  };

  if (!group) return <RankSkeleton />;
  return (
    <>
      <div className="category-tabs">
        {groups.map((g) => (
          <button
            key={g.id}
            className={`category-tab${gender === g.id ? ' active' : ''}`}
            onClick={() => selectGender(g.id)}
          >
            {g.name}
          </button>
        ))}
        <div className="rank-molds">
          {RANK_MOLDS.map((m) => (
            <button
              key={m.id}
              className={`category-tab${mold === m.id ? ' active' : ''}`}
              onClick={() => setMold(m.id)}
            >
              {m.name}
            </button>
          ))}
        </div>
      </div>
      <div className="category-tabs">
        {group.children.map((cat) => (
          <button
            key={cat.id}
            className={`category-tab${categoryId === cat.id ? ' active' : ''}`}
            onClick={() => setCategoryId(cat.id)}
          >
            {cat.name}
          </button>
        ))}
      </div>
      {categoryId && (
        // 用 key 让换榜单时从第一页重新加载
        <CategoryRanking key={`${gender}_${mold}_${categoryId}`} rankId={`${gender}_${mold}_${categoryId}`} />
      )}
    </>
  );
}

export default function Home() {
  const [boards, setBoards] = useState<RankBoardMeta[]>([]);
  const [active, setActive] = useState(lastTab);
  const [channel, setChannel] = useState(lastChannel);
  // 已拿到的榜（含从本地恢复的），切回来直接用，不重拉
  const [store, setStore] = useState<Record<string, BoardData>>({});
  const [errors, setErrors] = useState<Record<string, string>>({});
  const requested = useRef<Set<string>>(new Set());

  useEffect(() => {
    api.rankBoards().then((list) => {
      const restored: Record<string, BoardData> = {};
      list.forEach((b) => {
        const c = readBoardCache(b.id);
        if (c) restored[b.id] = c;
      });
      setStore(restored);
      setBoards(list);
      setActive((cur) => (cur === CATEGORY_TAB || list.some((b) => b.id === cur) ? cur : list[0]?.id || CATEGORY_TAB));
    });
  }, []);

  useEffect(() => {
    lastTab = active;
  }, [active]);

  useEffect(() => {
    lastChannel = channel;
  }, [channel]);

  // 首页先把当前榜单出完，稍后在后台预热各频道
  useEffect(() => {
    const t = window.setTimeout(prefetchChannels, 1200);
    return () => window.clearTimeout(t);
  }, []);

  const board = boards.find((b) => b.id === active);
  const data = store[active];
  const error = errors[active] || '';

  useEffect(() => {
    if (!board || requested.current.has(board.id)) return;
    // 本地恢复的数据还新鲜就不请求；过期的先照常显示，后台换成新的
    if (data && Date.now() - data.at < BOARD_TTL) return;
    const id = board.id;
    requested.current.add(id);
    api
      .rankBoard(id)
      .then((res) => {
        // 拉失败返回空列表时保留旧数据
        if (res.books.length === 0 && data) return;
        const next = { books: res.books, desc: res.desc || board.desc, at: Date.now() };
        setStore((s) => ({ ...s, [id]: next }));
        if (res.books.length > 0) writeBoardCache(id, next);
      })
      .catch((e: Error) => {
        requested.current.delete(id);
        setErrors((s) => ({ ...s, [id]: e.message || '加载失败' }));
      });
  }, [board, data]);

  const channelMeta = CHANNELS.find((c) => c.tab === channel);
  const desc = channelMeta
    ? channelMeta.desc
    : active === CATEGORY_TAB ? '官网分类阅读榜与新书榜' : data?.desc || board?.desc || '';

  return (
    <div className="rank-page">
      <header className="rank-hero">
        <div className="rank-hero-row">
          <h1 className="rank-title">发现好书</h1>
          <nav className="channel-nav" aria-label="频道">
            {[{ tab: 0, name: '推荐' }, ...CHANNELS].map((c) => (
              <button
                key={c.tab}
                className={`channel-tab${channel === c.tab ? ' active' : ''}`}
                aria-current={channel === c.tab ? 'page' : undefined}
                onClick={() => setChannel(c.tab)}
              >
                {c.name}
              </button>
            ))}
          </nav>
        </div>
        <p className="rank-sub">{desc || '\u00a0'}</p>
      </header>

      {channelMeta ? (
        <Channel key={channelMeta.tab} tab={channelMeta.tab} />
      ) : boards.length === 0 ? (
        <div className="loading">加载中...</div>
      ) : (
        <>
          <nav className="rank-tabs">
            {[...boards, { id: CATEGORY_TAB, name: '分类' }].map((b) => (
              <button
                key={b.id}
                className={`rank-tab${active === b.id ? ' active' : ''}`}
                onClick={() => setActive(b.id)}
              >
                {b.name}
              </button>
            ))}
          </nav>

          {active === CATEGORY_TAB ? (
            <CategoryBrowser />
          ) : error && !data ? (
            <div className="empty-state"><p>{error}</p></div>
          ) : !data ? (
            <RankSkeleton />
          ) : data.books.length === 0 ? (
            <div className="empty-state"><p>这个榜单暂时没有数据，请稍后再试</p></div>
          ) : (
            // key 跟着榜走，切榜时整块重挂一次，触发淡入动画
            <div className="rank-grid board-fade" key={active}>
              {data.books.map((b, i) => <RankItem key={b.id} book={b} no={i + 1} />)}
            </div>
          )}
        </>
      )}
    </div>
  );
}

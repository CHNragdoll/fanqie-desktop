import { useEffect, useState } from 'react';
import { useNavigate } from 'react-router-dom';
import { LeftOutlined, RightOutlined } from '@ant-design/icons';
import * as api from '@/services/api';
import type { Book, ChannelSection } from '@/types';
import AudioShowcase from './AudioShowcase';
import { ComicMasthead, ComicPanelsSection, ComicRankSection, ComicStripSection } from './ComicSections';
import { Cover, metaOf, useRankList, useTrack } from './parts';
import ClassicShowcase from './ClassicShowcase';
import { KnowledgeListSection } from './KnowledgeSections';

// 书城频道（番茄 App 顶部的经典、漫画等）：版块按内容挑排版，
// 带子榜的做成「榜首大卡 + 名次列表」，书多的做横向书架，书少的做带简介的精选卡
// theme 决定频道的整体气质（见 index.css 的 ch-theme-*），showcase 的频道首屏放展台：经典是一本摊开的古籍（只有经典用书的样式），听书是播客式的唱片台；
// 漫画另有一套分镜版式（ComicSections）
export const CHANNELS = [
  { tab: 11, name: '经典', desc: '出版名著与经典好书', theme: 'classic', showcase: true },
  { tab: 12, name: '知识', desc: '读懂一本书，学一点新东西', theme: 'knowledge', showcase: false },
  { tab: 5, name: '听书', desc: '适合边听边看的热门网文', theme: 'audio', showcase: true },
  { tab: 9, name: '漫画', desc: '番茄漫画排行与精选', theme: 'comic', showcase: false },
  { tab: 3, name: '新上架', desc: '刚上架的新书', theme: 'fresh', showcase: false },
] as const;

// 频道内容同一时段基本固定，按频道存本地，一小时内直接用
const CACHE_KEY = 'fanqie.channel.';
const TTL = 60 * 60 * 1000;
// 书不多的版块用带简介的大卡，多的用横向书架
const SPOTLIGHT_MAX = 6;
// 展台至少要有这么多本才摆得起来
const STAGE_MIN = 3;
// 预热时每个频道预载的封面数，够首屏用
const PREFETCH_COVERS = 12;

type Cached = { sections: ChannelSection[]; at: number };

function readCache(tab: number): Cached | null {
  try {
    const raw = JSON.parse(localStorage.getItem(CACHE_KEY + tab) || 'null');
    return raw && Array.isArray(raw.sections) && raw.sections.length ? raw : null;
  } catch {
    return null;
  }
}

function writeCache(tab: number, sections: ChannelSection[]) {
  try {
    localStorage.setItem(CACHE_KEY + tab, JSON.stringify({ sections, at: Date.now() }));
  } catch {
    /* 存不下就每次现拉 */
  }
}

// 同一频道只发一个请求：预热和页面打开撞在一起时共用
const inflight = new Map<number, Promise<ChannelSection[]>>();

function loadChannel(tab: number): Promise<ChannelSection[]> {
  let p = inflight.get(tab);
  if (!p) {
    p = api
      .channel(tab)
      .then((sections) => {
        if (sections.length) writeCache(tab, sections);
        return sections;
      })
      .finally(() => inflight.delete(tab));
    inflight.set(tab, p);
  }
  return p;
}

const fresh = (tab: number) => {
  const c = readCache(tab);
  return !!c && Date.now() - c.at < TTL;
};

/** 进发现页时在后台挨个把频道拉好，顺带预载每个频道前几张封面，切过去就不用等骨架屏 */
export async function prefetchChannels() {
  for (const { tab } of CHANNELS) {
    if (fresh(tab)) continue;
    try {
      const sections = await loadChannel(tab);
      for (const b of sections.flatMap((s) => s.books).slice(0, PREFETCH_COVERS)) {
        if (b.cover) new Image().src = b.cover;
      }
    } catch {
      /* 预热失败不打扰，真正打开频道时会再拉 */
    }
  }
}

/** 排行榜版块：左侧榜首大卡（封面虚化铺底），右侧两列名次 */
function RankSection({ tab, section }: { tab: number; section: ChannelSection }) {
  const nav = useNavigate();
  const { algo, books, top, shown, loading, error, expanded, pick, expand } = useRankList(tab, section);

  return (
    <section className="ch-section">
      <header className="ch-head">
        <h2 className="ch-title">{section.name}</h2>
        {section.ranks.length > 1 && (
          <div className="ch-pills" role="tablist">
            {section.ranks.map((r) => (
              <button
                key={r.algo}
                role="tab"
                aria-selected={algo === r.algo}
                className={`ch-pill${algo === r.algo ? ' active' : ''}`}
                onClick={() => pick(r.algo)}
              >
                {r.name}
              </button>
            ))}
          </div>
        )}
      </header>

      {error && !books.length ? (
        <div className="ch-empty">{error}</div>
      ) : !top ? (
        <div className="ch-rank ch-loading" />
      ) : (
        <div className={`ch-rank board-fade${loading ? ' is-loading' : ''}`} key={algo}>
          <article className="ch-champion" onClick={() => nav(`/book/${top.id}`)}>
            <div className="ch-champion-bg" style={{ backgroundImage: top.cover ? `url("${top.cover}")` : undefined }} />
            <Cover book={top} className="ch-champion-cover" />
            <div className="ch-champion-body">
              <span className="ch-champion-no">No.1</span>
              <h3 className="ch-champion-title">{top.title}</h3>
              <p className="ch-champion-meta">{metaOf(top)}</p>
              {top.description && <p className="ch-champion-desc">{top.description}</p>}
              <span className="ch-champion-cta">查看详情</span>
            </div>
          </article>

          <ol className="ch-list" start={2}>
            {shown.map((b, i) => (
              <li key={b.id} className="ch-row" onClick={() => nav(`/book/${b.id}`)} title={b.title}>
                <span className={`ch-no${i < 2 ? ' hot' : ''}`}>{i + 2}</span>
                <Cover book={b} className="ch-row-cover" />
                <div className="ch-row-body">
                  <div className="ch-row-title">{b.title}</div>
                  <div className="ch-row-meta">{metaOf(b)}</div>
                </div>
              </li>
            ))}
          </ol>
        </div>
      )}

      {!expanded && top && (
        <button className="ch-more" onClick={expand} disabled={loading}>
          {loading ? '加载中…' : '展开完整榜单'}
        </button>
      )}
    </section>
  );
}

/** 书少的版块：带简介的横排大卡 */
function SpotlightSection({ section }: { section: ChannelSection }) {
  const nav = useNavigate();
  return (
    <section className="ch-section">
      <header className="ch-head">
        <h2 className="ch-title">{section.name}</h2>
      </header>
      <div className="ch-spotlight">
        {section.books.map((b) => (
          <article key={b.id} className="ch-spot" onClick={() => nav(`/book/${b.id}`)}>
            <Cover book={b} className="ch-spot-cover" />
            <div className="ch-spot-body">
              <h3 className="ch-spot-title">{b.title}</h3>
              <p className="ch-spot-meta">{metaOf(b)}</p>
              {b.description && <p className="ch-spot-desc">{b.description}</p>}
            </div>
          </article>
        ))}
      </div>
    </section>
  );
}

/** 书多的版块：横向书架，两侧按钮整屏翻动 */
function ShelfSection({ section }: { section: ChannelSection }) {
  const nav = useNavigate();
  const { trackRef, edge, update, page } = useTrack(section.books.length);

  return (
    <section className="ch-section">
      <header className="ch-head">
        <h2 className="ch-title">{section.name}</h2>
        <div className="ch-arrows">
          <button className="ch-arrow" onClick={() => page(-1)} disabled={edge.start} aria-label="上一页">
            <LeftOutlined />
          </button>
          <button className="ch-arrow" onClick={() => page(1)} disabled={edge.end} aria-label="下一页">
            <RightOutlined />
          </button>
        </div>
      </header>
      <div className={`ch-shelf${edge.start ? '' : ' fade-start'}${edge.end ? '' : ' fade-end'}`}>
        <div className="ch-track" ref={trackRef} onScroll={update}>
          {section.books.map((b) => (
            <article key={b.id} className="ch-card" onClick={() => nav(`/book/${b.id}`)} title={b.title}>
              <Cover book={b} />
              <h3 className="ch-card-title">{b.title}</h3>
              <p className="ch-card-meta">{b.author}</p>
            </article>
          ))}
        </div>
      </div>
    </section>
  );
}

// 子榜书单在内存里留一份，切回频道时展台不用再等
const rankCache = new Map<string, Book[]>();

/**
 * 展台摆哪些书：
 * 1. 有不带子榜、书够多的版块，就把第一个这样的版块整块搬上展台，下面不再重复出现；
 * 2. 版块全带子榜（或剩下的都只有几本）时，借第一个多子榜版块的最后一个子榜：
 *    下面的榜单默认停在第一个子榜，首屏两处的书不一样。这份书单要另外拉，拉不到就不摆展台。
 */
function pickStage(sections: ChannelSection[]) {
  const whole = sections.find((s) => !s.ranks.length && s.books.length > SPOTLIGHT_MAX);
  if (whole) return { section: whole, algo: undefined, label: whole.name };
  const ranked = sections.find((s) => s.ranks.length > 1);
  if (!ranked) return null;
  const sub = ranked.ranks[ranked.ranks.length - 1];
  return { section: ranked, algo: sub.algo, label: sub.name === ranked.name ? sub.name : `${ranked.name} · ${sub.name}` };
}

function useStage(tab: number, sections: ChannelSection[] | undefined, enabled: boolean) {
  const stage = enabled && sections ? pickStage(sections) : null;
  const key = stage?.algo === undefined ? '' : `${tab}.${stage.section.id}.${stage.algo}`;
  // 借来的书单放在 rankCache 里，拉到后用这个计数触发重画
  const [, bump] = useState(0);

  useEffect(() => {
    if (!key || !stage || rankCache.has(key)) return;
    let alive = true;
    api
      .channelRank(tab, stage.section.id, stage.algo!)
      .then((list) => {
        rankCache.set(key, list);
        if (alive) bump((n) => n + 1);
      })
      .catch(() => {
        /* 拉不到就不摆展台，下面的榜单照常 */
      });
    return () => {
      alive = false;
    };
  }, [key]); // eslint-disable-line react-hooks/exhaustive-deps

  if (!stage) return null;
  const books = key ? rankCache.get(key) || [] : stage.section.books;
  if (books.length < STAGE_MIN) return null;
  // 整块搬上展台的版块，下面就不再排一遍
  return { books, label: stage.label, takenId: key ? undefined : stage.section.id };
}

function ChannelSkeleton() {
  return (
    <div className="ch-skeleton">
      <div className="skeleton-line short" />
      <div className="ch-rank ch-loading" />
    </div>
  );
}

export default function Channel({ tab }: { tab: number }) {
  const [data, setData] = useState<Cached | null>(() => readCache(tab));
  const [error, setError] = useState('');
  const meta = CHANNELS.find((c) => c.tab === tab);

  useEffect(() => {
    const cached = readCache(tab);
    setData(cached);
    setError('');
    if (fresh(tab)) return;
    let alive = true;
    loadChannel(tab)
      .then((sections) => alive && sections.length > 0 && setData({ sections, at: Date.now() }))
      .catch((e: Error) => alive && setError(e.message || '加载失败'));
    return () => {
      alive = false;
    };
  }, [tab]);

  const stage = useStage(tab, data?.sections, !!meta?.showcase);

  if (!data) {
    return error ? <div className="empty-state"><p>{error}</p></div> : <ChannelSkeleton />;
  }

  const comic = meta?.theme === 'comic';
  const sections = data.sections.filter((s) => s.id !== stage?.takenId);

  return (
    <div className={`ch-page board-fade ch-theme-${meta?.theme || 'classic'}`} key={tab}>
      {stage && meta?.theme === 'classic' && <ClassicShowcase label={stage.label} books={stage.books} />}
      {stage && meta?.theme === 'audio' && <AudioShowcase label={stage.label} books={stage.books} />}
      {comic && <ComicMasthead sections={data.sections} />}
      {sections.map((s, i) =>
        comic ? (
          s.ranks.length ? (
            <ComicRankSection key={s.id} tab={tab} section={s} no={i + 1} />
          ) : s.books.length <= SPOTLIGHT_MAX ? (
            <ComicPanelsSection key={s.id} section={s} no={i + 1} />
          ) : (
            <ComicStripSection key={s.id} section={s} no={i + 1} />
          )
        ) : s.ranks.length ? (
          <RankSection key={s.id} tab={tab} section={s} />
        ) : meta?.theme === 'knowledge' ? (
          <KnowledgeListSection key={s.id} tab={tab} section={s} />
        ) : s.books.length <= SPOTLIGHT_MAX ? (
          <SpotlightSection key={s.id} section={s} />
        ) : (
          <ShelfSection key={s.id} section={s} />
        ),
      )}
    </div>
  );
}

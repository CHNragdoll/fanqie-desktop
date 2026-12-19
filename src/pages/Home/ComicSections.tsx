import type { ReactNode } from 'react';
import { useNavigate } from 'react-router-dom';
import { LeftOutlined, RightOutlined } from '@ant-design/icons';
import type { Book, ChannelSection } from '@/types';
import { metaOf, pad2, useRankList, useTrack } from './parts';

// 漫画频道的版块：按漫画杂志的分镜页排，墨线框、格间留白、大号数字。
// 和其他频道用同一份数据，只是版式另写一套（样式见 index.css 的 cm-*）

/** 版块标题：编号色块、斜体粗字、一条贯穿的墨线 */
function ComicHead({ no, title, children }: { no: number; title: string; children?: ReactNode }) {
  return (
    <header className="cm-head">
      <span className="cm-head-no">{pad2(no)}</span>
      <h2 className="cm-title">{title}</h2>
      <i className="cm-head-rule" />
      {children}
    </header>
  );
}

/** 一格：封面铺满，墨线框，悬停时出集中线 */
function Panel({ book, className, children }: { book: Book; className?: string; children?: ReactNode }) {
  const nav = useNavigate();
  return (
    <article className={`cm-panel ${className || ''}`} onClick={() => nav(`/book/${book.id}`)} title={book.title}>
      <div className="cm-art">
        <img
          src={book.cover || undefined}
          alt={book.title}
          loading="lazy"
          onError={(e) => {
            (e.target as HTMLImageElement).style.visibility = 'hidden';
          }}
        />
      </div>
      {children}
    </article>
  );
}

/** 刊头：频道最上面一条，期号用当月，部数是这一页真实的书数 */
export function ComicMasthead({ sections }: { sections: ChannelSection[] }) {
  const now = new Date();
  const total = new Set(sections.flatMap((s) => s.books.map((b) => b.id))).size;
  return (
    <div className="cm-mast" aria-hidden="true">
      <b>COMICS</b>
      <span>番茄漫画</span>
      <i />
      <span>
        {now.getFullYear()} / {pad2(now.getMonth() + 1)} 月号
      </span>
      <span>本期 {total} 部</span>
    </div>
  );
}

/** 排行榜：榜首占一整幅大格，二三名各一格，其余排成目录 */
export function ComicRankSection({ tab, section, no }: { tab: number; section: ChannelSection; no: number }) {
  const nav = useNavigate();
  const { algo, books, top, shown, loading, error, expanded, pick, expand } = useRankList(tab, section);
  const subs = shown.slice(0, 2);
  const rest = shown.slice(2);

  return (
    <section className="ch-section cm-section">
      <ComicHead no={no} title={section.name}>
        {section.ranks.length > 1 && (
          <div className="cm-tabs" role="tablist">
            {section.ranks.map((r) => (
              <button
                key={r.algo}
                role="tab"
                aria-selected={algo === r.algo}
                className={`cm-tab${algo === r.algo ? ' active' : ''}`}
                onClick={() => pick(r.algo)}
              >
                {r.name}
              </button>
            ))}
          </div>
        )}
      </ComicHead>

      {error && !books.length ? (
        <div className="ch-empty">{error}</div>
      ) : !top ? (
        <div className="ch-rank ch-loading" />
      ) : (
        <div className={`cm-rank board-fade${loading ? ' is-loading' : ''}${expanded ? ' expanded' : ''}`} key={algo}>
          <Panel book={top} className="cm-rank-top">
            <span className="cm-big-no">1</span>
            <div className="cm-caption">
              <h3 className="cm-caption-title">{top.title}</h3>
              <p className="cm-caption-meta">{metaOf(top)}</p>
            </div>
            {top.description && <p className="cm-narration">{top.description}</p>}
          </Panel>

          <div className="cm-rank-side">
            {subs.map((b, i) => (
              <Panel key={b.id} book={b} className="cm-rank-sub">
                <div className="cm-sub-body">
                  <span className="cm-sub-no">{i + 2}</span>
                  <h3 className="cm-sub-title">{b.title}</h3>
                  <p className="cm-sub-meta">{metaOf(b)}</p>
                  {b.description && <p className="cm-sub-desc">{b.description}</p>}
                </div>
              </Panel>
            ))}

            <ol className="cm-index" start={4}>
              {rest.map((b, i) => (
                <li key={b.id} className="cm-index-row" onClick={() => nav(`/book/${b.id}`)} title={b.title}>
                  <span className="cm-index-no">{pad2(i + 4)}</span>
                  <div className="cm-index-body">
                    <div className="cm-index-title">{b.title}</div>
                    <div className="cm-index-meta">{metaOf(b)}</div>
                  </div>
                </li>
              ))}
            </ol>
          </div>
        </div>
      )}

      {!expanded && top && (
        <button className="cm-more" onClick={expand} disabled={loading}>
          {loading ? '加载中…' : '展开完整榜单'}
        </button>
      )}
    </section>
  );
}

/** 书少的版块：大小不一的分格拼成一页，奇偶版块左右镜像 */
export function ComicPanelsSection({ section, no }: { section: ChannelSection; no: number }) {
  return (
    <section className="ch-section cm-section">
      <ComicHead no={no} title={section.name} />
      <div className={`cm-panels${no % 2 ? '' : ' flip'}`} data-count={section.books.length}>
        {section.books.map((b, i) => (
          <Panel key={b.id} book={b} className="cm-cell">
            <span className="cm-cell-no">{pad2(i + 1)}</span>
            <div className="cm-caption">
              <h3 className="cm-caption-title">{b.title}</h3>
              <p className="cm-caption-meta">{metaOf(b)}</p>
              {b.description && <p className="cm-caption-desc">{b.description}</p>}
            </div>
          </Panel>
        ))}
      </div>
    </section>
  );
}

/** 书多的版块：斜切的连载条，横向翻 */
export function ComicStripSection({ section, no }: { section: ChannelSection; no: number }) {
  const { trackRef, edge, update, page } = useTrack(section.books.length);
  return (
    <section className="ch-section cm-section">
      <ComicHead no={no} title={section.name}>
        <div className="cm-arrows">
          <button className="cm-arrow" onClick={() => page(-1)} disabled={edge.start} aria-label="上一页">
            <LeftOutlined />
          </button>
          <button className="cm-arrow" onClick={() => page(1)} disabled={edge.end} aria-label="下一页">
            <RightOutlined />
          </button>
        </div>
      </ComicHead>
      <div className="cm-strip" ref={trackRef} onScroll={update}>
        {section.books.map((b, i) => (
          <div key={b.id} className="cm-frame">
            <Panel book={b} className="cm-frame-panel">
              <span className="cm-frame-no">{pad2(i + 1)}</span>
            </Panel>
            <h3 className="cm-frame-title">{b.title}</h3>
            <p className="cm-frame-meta">{b.author}</p>
          </div>
        ))}
      </div>
    </section>
  );
}

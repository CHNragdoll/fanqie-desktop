import { useMemo, useState } from 'react';
import { useNavigate } from 'react-router-dom';
import * as api from '@/services/api';
import type { Book, ChannelSection } from '@/types';
import { Cover, pad2 } from './parts';
import { readCountText } from './format';

// 知识频道：接口只给一个「猜你喜欢」，做成一份可以一直往下续的知识书单。
// 头一本做成笔记本上的导读大卡，其余是带简介的索引卡；分类按书里实际出现的类别现算
const CATEGORY_MAX = 6;

function byCategory(books: Book[]) {
  const count = new Map<string, number>();
  books.forEach((b) => b.category && count.set(b.category, (count.get(b.category) || 0) + 1));
  return [...count.entries()].sort((a, b) => b[1] - a[1]).slice(0, CATEGORY_MAX).map(([c]) => c);
}

export function KnowledgeListSection({ tab, section }: { tab: number; section: ChannelSection }) {
  const nav = useNavigate();
  const [books, setBooks] = useState(section.books);
  const [cat, setCat] = useState('');
  const [loading, setLoading] = useState(false);
  const [error, setError] = useState('');
  const cats = useMemo(() => byCategory(books), [books]);
  const shown = cat ? books.filter((b) => b.category === cat) : books;
  const [lead, ...rest] = shown;

  // 同一个版块每拉一次换一批推荐，去重后续到书单末尾
  const more = () => {
    setLoading(true);
    setError('');
    api
      .channelRank(tab, section.id, 0)
      .then((list) =>
        setBooks((cur) => {
          const seen = new Set(cur.map((b) => b.id));
          return [...cur, ...list.filter((b) => !seen.has(b.id))];
        }),
      )
      .catch((e: Error) => setError(e.message || '加载失败'))
      .finally(() => setLoading(false));
  };

  return (
    <section className="ch-section kn-section">
      <header className="kn-head">
        <div>
          <h2 className="ch-title">{section.name}</h2>
          <p className="kn-sub">为你挑的 {books.length} 本知识书</p>
        </div>
        {cats.length > 1 && (
          <div className="kn-cats" role="tablist">
            {['', ...cats].map((c) => (
              <button key={c || 'all'} role="tab" aria-selected={cat === c} className={`kn-cat${cat === c ? ' active' : ''}`} onClick={() => setCat(c)}>
                {c || '全部'}
              </button>
            ))}
          </div>
        )}
      </header>

      {lead && (
        <article className="kn-lead board-fade" key={`${cat}-${lead.id}`} onClick={() => nav(`/book/${lead.id}`)}>
          <Cover book={lead} className="kn-lead-cover" />
          <div className="kn-lead-body">
            <span className="kn-kicker">今日导读{lead.category ? ` · ${lead.category}` : ''}</span>
            <h3 className="kn-lead-title">{lead.title}</h3>
            <p className="kn-lead-meta">{[lead.author, readCountText(lead.readCount)].filter(Boolean).join(' · ')}</p>
            {lead.description && <blockquote className="kn-lead-desc">{lead.description}</blockquote>}
            <span className="kn-lead-cta">开始了解 →</span>
          </div>
        </article>
      )}

      <ol className="kn-grid">
        {rest.map((b, i) => (
          <li key={b.id} className="kn-card" onClick={() => nav(`/book/${b.id}`)} title={b.title}>
            <span className="kn-no">{pad2(i + 2)}</span>
            <Cover book={b} className="kn-card-cover" />
            <div className="kn-card-body">
              <h3 className="kn-card-title">{b.title}</h3>
              <p className="kn-card-meta">
                {b.category && <span className="kn-tag">{b.category}</span>}
                {b.author}
              </p>
              {b.description && <p className="kn-card-desc">{b.description}</p>}
            </div>
          </li>
        ))}
      </ol>

      {error && <div className="ch-empty">{error}</div>}
      <button className="kn-more" onClick={more} disabled={loading}>
        {loading ? '正在挑书…' : cat ? `再推荐一批（当前只看「${cat}」）` : '再推荐一批'}
      </button>
    </section>
  );
}

import { useEffect, useRef, useState } from 'react';
import { useParams, useNavigate } from 'react-router-dom';
import { ArrowLeftOutlined } from '@ant-design/icons';
import { loadCatalog, peekCatalog } from '@/services/catalog';
import { useBookshelf } from '@/stores/bookshelf';
import { OfflineButton, OfflineHints } from '@/components/OfflineActions';
import type { Book, Chapter } from '@/types';

// 从正文退回来要落在原来的位置，别又滚到顶部
const scrollMemo = new Map<string, number>();

export default function BookDetail() {
  const { id } = useParams<{ id: string }>();
  const nav = useNavigate();
  const { isInShelf, add, remove } = useBookshelf();

  const [book, setBook] = useState<Book | null>(null);
  const [chapters, setChapters] = useState<Chapter[]>([]);
  const [loading, setLoading] = useState(true);
  const [offlineErr, setOfflineErr] = useState('');

  const inShelf = id ? isInShelf(id) : false;
  const contentRef = useRef<HTMLDivElement>(null);

  useEffect(() => {
    if (!id) return;
    let alive = true;

    // 缓存命中就直接铺出来，不再进 loading 态（阅读页也会往同一个缓存里写）
    const hit = peekCatalog(id);
    if (hit) {
      setBook(hit.book);
      setChapters(hit.chapters);
      setLoading(false);
    } else {
      setLoading(true);
      loadCatalog(id)
        .then((entry) => {
          if (!alive) return;
          setBook(entry.book);
          setChapters(entry.chapters);
          setLoading(false);
        })
        .catch(() => {
          if (alive) setLoading(false);
        });
    }

    return () => {
      alive = false;
    };
  }, [id]);

  // 页面在布局的 .content 里滚动：内容铺好后恢复上次位置，滚动时记下
  useEffect(() => {
    if (loading || !id) return;
    const el = contentRef.current?.closest('.content') as HTMLElement | null;
    if (!el) return;
    const saved = scrollMemo.get(id);
    if (saved) el.scrollTop = saved;
    const onScroll = () => scrollMemo.set(id, el.scrollTop);
    el.addEventListener('scroll', onScroll, { passive: true });
    return () => el.removeEventListener('scroll', onScroll);
  }, [id, loading]);

  // 站内来过就后退，直接从链接进来的退到发现页
  const goBack = () => {
    const idx = (window.history.state as { idx?: number } | null)?.idx;
    if (typeof idx === 'number' && idx > 0) nav(-1);
    else nav('/');
  };

  const backBar = (
    <button className="detail-back" onClick={goBack}>
      <ArrowLeftOutlined /> 返回
    </button>
  );

  if (loading) {
    return (
      <div>
        {backBar}
        <div className="detail-skeleton">
          <div className="skeleton-cover" />
          <div className="detail-skeleton-info">
            <div className="skeleton-line big" />
            <div className="skeleton-line short" />
            <div className="skeleton-line" />
            <div className="skeleton-line" />
            <div className="skeleton-line short" />
          </div>
        </div>
      </div>
    );
  }
  if (!book) {
    return (
      <div>
        {backBar}
        <div className="empty-state"><p>书籍不存在</p></div>
      </div>
    );
  }

  const startReading = () => {
    if (chapters.length > 0) {
      nav(`/reader/${book.id}/${chapters[0].id}`);
    }
  };

  return (
    <div ref={contentRef}>
      {backBar}
      <div className="detail-header">
        <img className="detail-cover" src={book.cover || undefined} alt={book.title} />
        <div className="detail-info">
          <h1 className="detail-title">{book.title}</h1>
          <div className="detail-meta">
            <span>{book.author}</span>
            <span>{book.category}</span>
            <span>{book.status}</span>
            {book.wordCount > 0 && (
              <span>{(book.wordCount / 10000).toFixed(1)}万字</span>
            )}
          </div>
          <p className="detail-desc">{book.description}</p>
          <div className="detail-actions">
            <button className="btn-primary" onClick={startReading}>
              开始阅读
            </button>
            <button
              className="btn-secondary"
              onClick={() => inShelf ? remove(book.id) : add(book)}
            >
              {inShelf ? '移出书架' : '加入书架'}
            </button>
            <OfflineButton bookId={book.id} chapterCount={chapters.length} onError={setOfflineErr} />
          </div>
          <OfflineHints bookId={book.id} error={offlineErr} />
        </div>
      </div>

      <h2 className="section-title">目录（{chapters.length}章）</h2>
      <ul className="chapter-list">
        {chapters.map((ch) => (
          <li
            key={ch.id}
            className="chapter-item"
            onClick={() => nav(`/reader/${book.id}/${ch.id}`)}
          >
            {ch.title}
            {ch.isVip && <span style={{ color: 'var(--accent)', marginLeft: 6, fontSize: 11 }}>VIP</span>}
          </li>
        ))}
      </ul>
    </div>
  );
}

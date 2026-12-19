import { useEffect, useState } from 'react';
import { Drawer } from 'antd';
import { StarFilled, StarOutlined } from '@ant-design/icons';
import { loadCatalog, peekCatalog } from '@/services/catalog';
import { OfflineButton, OfflineHints } from '@/components/OfflineActions';
import type { Book } from '@/types';

interface Props {
  open: boolean;
  onClose: () => void;
  bookId: string;
  chapterCount: number;
  inShelf: boolean;
  onToggleShelf: () => void;
  /** macOS 非全屏时，抽屉顶部要让开红绿灯 */
  topInset: boolean;
}

/** 阅读页右侧的书籍详情：不离开正文就能看简介、收藏、下载离线 */
export default function BookInfoDrawer({ open, onClose, bookId, chapterCount, inShelf, onToggleShelf, topInset }: Props) {
  const [book, setBook] = useState<Book | null>(() => peekCatalog(bookId)?.book ?? null);
  const [offlineErr, setOfflineErr] = useState('');

  // 阅读页已经拉过目录，通常直接命中缓存
  useEffect(() => {
    if (!open) return;
    const hit = peekCatalog(bookId);
    if (hit) {
      setBook(hit.book);
      return;
    }
    let alive = true;
    loadCatalog(bookId)
      .then((e) => alive && setBook(e.book))
      .catch(() => {});
    return () => {
      alive = false;
    };
  }, [open, bookId]);

  return (
    <Drawer
      open={open}
      onClose={onClose}
      width={360}
      className={`book-info-drawer${topInset ? ' inset' : ''}`}
      title="书籍详情"
    >
      {!book ? (
        <div className="toc-empty">加载中…</div>
      ) : (
        <>
          <div className="info-head">
            <img className="info-cover" src={book.cover || undefined} alt={book.title} />
            <div className="info-main">
              <h2 className="info-title">{book.title}</h2>
              <div className="info-meta">{book.author}</div>
              <div className="info-meta">
                {[book.category, book.status, book.wordCount > 0 && `${(book.wordCount / 10000).toFixed(1)}万字`]
                  .filter(Boolean)
                  .join(' · ')}
              </div>
              <div className="info-meta">共 {chapterCount} 章</div>
            </div>
          </div>
          <div className="detail-actions info-actions">
            <button className="btn-secondary" onClick={onToggleShelf}>
              {inShelf ? <StarFilled /> : <StarOutlined />} {inShelf ? '移出书架' : '加入书架'}
            </button>
            <OfflineButton bookId={book.id} chapterCount={chapterCount} onError={setOfflineErr} />
          </div>
          <OfflineHints bookId={book.id} error={offlineErr} />
          {book.description && <p className="info-desc">{book.description}</p>}
        </>
      )}
    </Drawer>
  );
}

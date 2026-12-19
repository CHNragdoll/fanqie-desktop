import type { AnimationEvent, CSSProperties, KeyboardEvent } from 'react';
import { useNavigate } from 'react-router-dom';
import { CaretRightFilled, LeftOutlined, RightOutlined } from '@ant-design/icons';
import type { Book } from '@/types';
import { readCountText } from './format';
import { Cover, pad2, useCarousel } from './parts';

// 听书频道的展台：按播客 App 的样子做。方形专辑封面，后面滑出半张黑胶，
// 右边是节目信息和一颗圆形播放键，底下一排缓缓起伏的频谱；换书就是换一张碟

const INTERVAL = 7000;
// 频谱的条数；每条的高度和节奏按序号错开，免得整排一起跳
const BARS = 64;
const bars = Array.from({ length: BARS }, (_, k) => ({
  '--h': (0.3 + 0.7 * Math.abs(Math.sin(k * 1.7) * Math.cos(k * 0.45))).toFixed(2),
  '--d': `${(1.3 + ((k * 37) % 11) / 10).toFixed(1)}s`,
  '--o': `${(-((k * 53) % 17) / 10).toFixed(1)}s`,
})) as CSSProperties[];

/** 一张碟：黑胶在后，封套在前 */
function Deck({ book, className, onAnimationEnd }: { book: Book; className?: string; onAnimationEnd?: (e: AnimationEvent) => void }) {
  return (
    <div className={`au-deck ${className || ''}`} onAnimationEnd={onAnimationEnd}>
      <div className="au-disc">
        <i>
          <b style={{ backgroundImage: book.cover ? `url("${book.cover}")` : undefined }} />
        </i>
      </div>
      <Cover book={book} className="au-sleeve" />
    </div>
  );
}

export default function AudioShowcase({ label, books }: { label: string; books: Book[] }) {
  const nav = useNavigate();
  const { i, from, n, go, settle, paused, hover, thumbsRef } = useCarousel(books.length, INTERVAL);
  const book = books[i];
  // 项目里的听书在阅读页里开，没有能直接起播的入口，播放键先带到详情页
  const open = () => nav(`/book/${book.id}`);

  const onKey = (e: KeyboardEvent) => {
    if (e.key === 'ArrowLeft') go(i - 1, -1);
    else if (e.key === 'ArrowRight') go(i + 1, 1);
    else if (e.key === 'Enter') open();
    else return;
    e.preventDefault();
  };

  const plays = readCountText(book.readCount);

  return (
    <section
      className="ch-section ch-showcase au-showcase"
      tabIndex={0}
      onKeyDown={onKey}
      {...hover}
      aria-roledescription="carousel"
      aria-label={label}
    >
      <div className={`au-stage${paused ? ' paused' : ''}`}>
        <div className="ch-stage-bg" key={`bg-${book.id}`} style={{ backgroundImage: book.cover ? `url("${book.cover}")` : undefined }} />

        <div className="au-turntable" onClick={open} title={book.title}>
          {/* 换碟：上一张收回去，新的一张滑出来 */}
          {from >= 0 && (
            <Deck
              key={`out-${n}`}
              book={books[from]}
              className="leaving"
              onAnimationEnd={(e) => e.animationName === 'au-sleeve-out' && settle()}
            />
          )}
          <Deck key={book.id} book={book} />
        </div>

        <div className="au-body" key={book.id}>
          <div className="au-kicker">
            <span>{label}</span>
            <span className="au-index">
              <b>{pad2(i + 1)}</b> / {pad2(books.length)}
            </span>
          </div>
          <h3 className="au-title">{book.title}</h3>
          {book.author && <p className="au-by">{book.author}</p>}
          <div className="au-tags">
            {plays && <span className="au-tag strong">{plays}</span>}
            {book.category && <span className="au-tag">{book.category}</span>}
            {book.status && <span className="au-tag">{book.status}</span>}
          </div>
          {book.description && <p className="au-desc">{book.description}</p>}
          <div className="au-actions">
            <button className="au-play" onClick={open} aria-label={`去听《${book.title}》`}>
              <CaretRightFilled />
            </button>
            <span className="au-play-hint">去听这本书</span>
            <div className="ch-arrows">
              <button className="ch-arrow" onClick={() => go(i - 1, -1)} aria-label="上一本">
                <LeftOutlined />
              </button>
              <button className="ch-arrow" onClick={() => go(i + 1, 1)} aria-label="下一本">
                <RightOutlined />
              </button>
            </div>
          </div>
        </div>

        <div className="au-spectrum" aria-hidden="true">
          {bars.map((style, k) => (
            <i key={k} style={style} />
          ))}
        </div>
        {/* 自动换碟的倒计时，做成播放进度；悬停时停住 */}
        <div className={`ch-stage-progress${paused ? ' paused' : ''}`} key={`p-${i}-${paused}`} />
      </div>

      <div className="ch-thumbs" ref={thumbsRef}>
        {books.map((b, k) => (
          <button
            key={b.id}
            className={`ch-thumb${k === i ? ' active' : ''}`}
            onClick={() => go(k, k < i ? -1 : 1)}
            title={b.title}
            aria-label={b.title}
          >
            <Cover book={b} />
          </button>
        ))}
      </div>
    </section>
  );
}

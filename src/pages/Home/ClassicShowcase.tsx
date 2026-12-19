import { useEffect, useState, type AnimationEvent, type CSSProperties, type KeyboardEvent, type ReactNode } from 'react';
import { useNavigate } from 'react-router-dom';
import { LeftOutlined, RightOutlined } from '@ant-design/icons';
import type { Book } from '@/types';
import { Cover, pad2, reducedMotion, useCarousel } from './parts';

// 经典频道的首屏展台（只有经典用）：一本摊开的古籍。左页贴封面，右页是这本书的竖排扉页；
// 换书就是翻一页（纸页分成几条竖条逐条弯过去），首次进频道先播一段合着的书被翻开的片头。
// 合着时封面上是第一本书自己的封面图和题签

// 自动翻到下一本的间隔
const INTERVAL = 7000;
// 翻动的那页切成几条竖条，条与条之间错开一点角度，纸才有弯的感觉（要和 index.css 的 --strips 一致）
const STRIPS = 4;
// 片头时长（要和 index.css 里 ch-intro-* 的时长一致）
const INTRO_MS = 3400;
// 竖排扉页放不下太长的简介，截到这个字数
const VERTICAL_DESC = 140;
// 片头一次会话只播一次
let introPlayed = false;

function clip(text: string, max: number) {
  return text.length > max ? `${text.slice(0, max).replace(/[，。、；：！？,.\s]+$/, '')}……` : text;
}

// 印章刻四个字：分类正好四个字就用分类，否则用藏书印
function sealOf(book: Book) {
  const c = (book.category || '').trim();
  return c.length === 4 ? c : '番茄藏书';
}

// 署名：接口给的作者名有的已经带了「著」
function bylineOf(book: Book) {
  const a = (book.author || '').trim();
  return !a || /[著编译绘]$/.test(a) ? a : `${a} 著`;
}

/** 左页：贴在纸上的封面 */
function CoverPage({ book }: { book: Book }) {
  return (
    <div className="ch-pg ch-pg-cover">
      <Cover book={book} className="ch-pg-plate" />
    </div>
  );
}

/** 右页：竖排扉页 */
function TextPage({ book, no, label }: { book: Book; no: number; label: string }) {
  const len = book.title.length;
  const desc = book.description || '';
  return (
    <div className="ch-pg ch-pg-text">
      <div className="ch-lp">
        <div className="ch-lp-kicker">
          <span>{label}</span>
          <span className="ch-lp-index">
            <b>{pad2(no)}</b>
          </span>
        </div>
        <h3 className="ch-lp-title" data-size={len <= 7 ? 'xl' : len <= 12 ? 'lg' : 'md'}>
          {book.title}
        </h3>
        <div className="ch-lp-by">
          <span>{bylineOf(book)}</span>
          <span className="ch-seal" aria-hidden="true">{sealOf(book)}</span>
        </div>
        {desc && <p className="ch-lp-desc">{clip(desc, len > 12 ? VERTICAL_DESC - 30 : VERTICAL_DESC)}</p>}
      </div>
    </div>
  );
}

/** 翻动的纸页：从书脊往外一条套一条，每条正反两面各露出整页内容的一段 */
function LeafStrip({ k, front, back }: { k: number; front: ReactNode; back: ReactNode }) {
  return (
    <div className="ch-leaf-strip" style={{ '--k': k } as CSSProperties}>
      <div className="ch-leaf-face front">
        <div className="ch-leaf-slice">{front}</div>
      </div>
      <div className="ch-leaf-face back">
        <div className="ch-leaf-slice">{back}</div>
      </div>
      {k < STRIPS - 1 && <LeafStrip k={k + 1} front={front} back={back} />}
    </div>
  );
}

/** label 是扉页的眉题（来源版块的名字） */
export default function ClassicShowcase({ label, books }: { label: string; books: Book[] }) {
  const nav = useNavigate();
  const [intro, setIntro] = useState(() => !introPlayed && !reducedMotion());
  // 片头期间不自动翻
  const { i, from: fromAt, dir, n, go: turn, settle, paused, hover, thumbsRef } = useCarousel(books.length, INTERVAL, intro);
  const st = { i, from: fromAt, dir, n };
  const book = books[st.i];

  const go = (next: number, d: 1 | -1) => {
    setIntro(false);
    turn(next, d);
  };

  useEffect(() => {
    introPlayed = true;
    if (!intro) return;
    const t = window.setTimeout(() => setIntro(false), INTRO_MS);
    return () => window.clearTimeout(t);
  }, []); // eslint-disable-line react-hooks/exhaustive-deps

  const onKey = (e: KeyboardEvent) => {
    if (e.key === 'ArrowLeft') go(st.i - 1, -1);
    else if (e.key === 'ArrowRight') go(st.i + 1, 1);
    else if (e.key === 'Enter') nav(`/book/${book.id}`);
    else return;
    e.preventDefault();
  };

  const onLeafEnd = (e: AnimationEvent) => {
    if (e.animationName === 'ch-leaf-turn') settle();
  };

  const flipping = st.from >= 0;
  const from = flipping ? st.from : st.i;
  // 翻的过程中，被纸页盖住的那一侧先垫上新书，另一侧留着旧书等纸页盖上来
  const leftAt = flipping && st.dir === 1 ? from : st.i;
  const rightAt = flipping && st.dir === -1 ? from : st.i;
  const coverPage = (i: number) => <CoverPage book={books[i]} />;
  const textPage = (i: number) => (
    <TextPage book={books[i]} no={i + 1} label={label} />
  );

  return (
    <section
      className={`ch-section ch-showcase ch-folio-showcase${intro ? ' is-intro' : ''}`}
      tabIndex={0}
      onKeyDown={onKey}
      {...hover}
      aria-roledescription="carousel"
      aria-label={label}
    >
      <div className="ch-stage">
        <div className="ch-stage-bg" key={`bg-${book.id}`} style={{ backgroundImage: book.cover ? `url("${book.cover}")` : undefined }} />

        <div className="ch-folio">
          <div className="ch-scene">
            <div
              className="ch-book"
              data-flip={flipping ? st.dir : undefined}
              onClick={() => (intro ? setIntro(false) : nav(`/book/${book.id}`))}
              title={book.title}
            >
              {/* 右半：封皮底板和扉页 */}
              <div className="ch-board" />
              <div className="ch-sheet right">{textPage(rightAt)}</div>

              {/* 只在片头里看得到的厚度：底封、书脊、两侧切口 */}
              {intro && (
                <>
                  <div className="ch-solid under" />
                  <div className="ch-solid spine" />
                  <div className="ch-solid fore" />
                  <div className="ch-solid foot" />
                </>
              )}

              {/* 封面：合着时盖在扉页上，翻开后它的里面就是左半边 */}
              <div className="ch-lid">
                <div className="ch-lid-front" aria-hidden="true">
                  {/* 封面是这本书自己的：贴它的封面图，题签写它的书名 */}
                  <Cover book={book} className="ch-lid-plate" />
                  <span className="ch-lid-label">{book.title}</span>
                  <i className="ch-lid-sheen" />
                </div>
                <div className="ch-lid-back">
                  <div className="ch-sheet left">{coverPage(leftAt)}</div>
                </div>
              </div>

              {flipping && (
                <div className="ch-leaf" key={st.n} data-dir={st.dir} onAnimationEnd={onLeafEnd}>
                  {st.dir === 1 ? (
                    <LeafStrip k={0} front={textPage(from)} back={coverPage(st.i)} />
                  ) : (
                    <LeafStrip k={0} front={coverPage(from)} back={textPage(st.i)} />
                  )}
                </div>
              )}
            </div>
          </div>
        </div>

        <div className="ch-stage-bar">
          <button className="ch-stage-cta" onClick={() => nav(`/book/${book.id}`)}>查看详情</button>
          <span className="ch-stage-index">
            <b>{pad2(st.i + 1)}</b> / {pad2(books.length)}
          </span>
          <div className="ch-arrows">
            <button className="ch-arrow" onClick={() => go(st.i - 1, -1)} aria-label="上一本">
              <LeftOutlined />
            </button>
            <button className="ch-arrow" onClick={() => go(st.i + 1, 1)} aria-label="下一本">
              <RightOutlined />
            </button>
          </div>
        </div>
        {/* 自动轮播的倒计时条，悬停时停住 */}
        {!intro && <div className={`ch-stage-progress${paused ? ' paused' : ''}`} key={`p-${st.i}-${paused}`} />}
      </div>

      <div className="ch-thumbs" ref={thumbsRef}>
        {books.map((b, i) => (
          <button
            key={b.id}
            className={`ch-thumb${i === st.i ? ' active' : ''}`}
            onClick={() => go(i, i < st.i ? -1 : 1)}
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

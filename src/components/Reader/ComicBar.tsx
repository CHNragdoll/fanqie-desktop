import { useEffect, useRef, useState } from 'react';
import { StepBackwardOutlined, StepForwardOutlined, UnorderedListOutlined } from '@ant-design/icons';
import type { ComicImage, ComicMode } from '@/types';

const MODES: { value: ComicMode; label: string; icon: JSX.Element }[] = [
  {
    value: 'scroll',
    label: '条漫',
    icon: <path d="M5.5 1.5h5v13h-5zM5.5 6h5M5.5 10.5h5" />,
  },
  {
    value: 'single',
    label: '单页',
    icon: <path d="M4 2.5h8v11H4z" />,
  },
  {
    value: 'double',
    label: '双页',
    icon: <path d="M1.5 3h6.5v10H1.5zM8 3h6.5v10H8z" />,
  },
];

/** 本话的进度条：一格一档，悬停预览那一格的缩略图，按下或拖动直接跳过去 */
function Scrubber({ images, index, rtl, onSeek, onScrubbing }: {
  images: ComicImage[];
  index: number;
  rtl: boolean;
  onSeek: (index: number) => void;
  onScrubbing: (on: boolean) => void;
}) {
  const ref = useRef<HTMLDivElement>(null);
  const [hover, setHover] = useState<number | null>(null);
  // 缩略图等鼠标停一下再取，划过整条进度时不会把每一格都请求一遍
  const [thumb, setThumb] = useState<number | null>(null);
  const [dragging, setDragging] = useState(false);
  const count = images.length;

  useEffect(() => {
    if (hover === null) {
      setThumb(null);
      return;
    }
    const t = window.setTimeout(() => setThumb(hover), 120);
    return () => window.clearTimeout(t);
  }, [hover]);

  const at = (clientX: number) => {
    const r = ref.current!.getBoundingClientRect();
    const x = Math.min(1, Math.max(0, (clientX - r.left) / r.width));
    return Math.min(count - 1, Math.floor((rtl ? 1 - x : x) * count));
  };
  /** 第 i 格在进度条上的位置（0–1，从阅读方向的起点算） */
  const ratio = (i: number) => (count > 1 ? i / (count - 1) : 1);
  const side = rtl ? 'right' : 'left';

  return (
    <div
      ref={ref}
      className={`comic-scrub${dragging ? ' dragging' : ''}`}
      role="slider"
      aria-label="本话进度"
      aria-valuemin={1}
      aria-valuemax={count}
      aria-valuenow={index + 1}
      onPointerDown={(e) => {
        if (!count) return;
        e.currentTarget.setPointerCapture(e.pointerId);
        setDragging(true);
        onScrubbing(true);
        onSeek(at(e.clientX));
      }}
      onPointerMove={(e) => {
        if (!count) return;
        const i = at(e.clientX);
        setHover(i);
        if (dragging && i !== index) onSeek(i);
      }}
      onPointerUp={() => {
        setDragging(false);
        onScrubbing(false);
      }}
      onPointerCancel={() => {
        setDragging(false);
        onScrubbing(false);
      }}
      onPointerLeave={() => !dragging && setHover(null)}
    >
      <div className="comic-scrub-track">
        <div className="comic-scrub-fill" style={{ [side]: 0, width: `${ratio(index) * 100}%` }} />
      </div>
      {count > 0 && <div className="comic-scrub-knob" style={{ [side]: `${ratio(index) * 100}%` }} />}
      {hover !== null && images[hover] && (
        <div className="comic-scrub-tip" style={{ [side]: `${((hover + 0.5) / count) * 100}%` }}>
          <div className="comic-scrub-thumb">
            {thumb === hover && <img src={images[hover].url} alt="" referrerPolicy="no-referrer" draggable={false} />}
          </div>
          <span>{hover + 1} / {count}</span>
        </div>
      )}
    </div>
  );
}

/** 漫画的底部控制条：悬浮在画面上的一条玻璃，不占版面。
 *  目录、上一话 / 下一话、本话进度条（带缩略图预览）、页码、条漫 / 单页 / 双页切换 */
export default function ComicBar(props: {
  visible: boolean;
  images: ComicImage[];
  /** 当前读到第几格 */
  index: number;
  chapterNo: number;
  chapterCount: number;
  mode: ComicMode;
  /** 进度条从右往左走（页漫的日漫顺序） */
  rtl: boolean;
  /** 不传就不显示模式切换：条漫切片的书只有条漫一种看法 */
  onMode?: (mode: ComicMode) => void;
  onSeek: (index: number) => void;
  onScrubbing: (on: boolean) => void;
  onChapter: (delta: 1 | -1) => void;
  onToc: () => void;
}) {
  const { images, index, chapterNo, chapterCount, mode } = props;
  // 日漫顺序下进度条从右往左走，左右两个按钮跟着对调成「下一话 / 上一话」，和翻页方向一致
  const chapterBtn = (side: 'left' | 'right') => {
    const delta = ((side === 'left') === props.rtl ? 1 : -1) as 1 | -1;
    return (
      <button
        className="comic-btn"
        title={delta > 0 ? '下一话（]）' : '上一话（[）'}
        disabled={delta > 0 ? chapterNo >= chapterCount : chapterNo <= 1}
        onClick={() => props.onChapter(delta)}
      >
        {side === 'left' ? <StepBackwardOutlined /> : <StepForwardOutlined />}
      </button>
    );
  };
  return (
    // 按下时不让按钮拿走焦点，否则之后按空格翻页会连带再点一次按钮
    <div className={`comic-bar${props.visible ? '' : ' hidden'}`} onMouseDown={(e) => e.preventDefault()}>
      <button className="comic-btn" title="目录（T）" onClick={props.onToc}>
        <UnorderedListOutlined />
      </button>
      <span className="comic-chapter">第 {chapterNo}<i>/{chapterCount}</i> 话</span>
      {chapterBtn('left')}
      <Scrubber images={images} index={index} rtl={props.rtl} onSeek={props.onSeek} onScrubbing={props.onScrubbing} />
      {chapterBtn('right')}
      <span className="comic-count"><b>{images.length ? index + 1 : 0}</b> / {images.length}</span>
      {props.onMode && (
      <div className="comic-modes">
        {MODES.map((m) => (
          <button
            key={m.value}
            className={m.value === mode ? 'active' : ''}
            title={`${m.label}（M 切换）`}
            onClick={() => props.onMode?.(m.value)}
          >
            <svg viewBox="0 0 16 16" width="16" height="16" fill="none" stroke="currentColor" strokeWidth="1.3" strokeLinejoin="round">
              {m.icon}
            </svg>
          </button>
        ))}
      </div>
      )}
    </div>
  );
}

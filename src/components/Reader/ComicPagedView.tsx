import { forwardRef, useCallback, useEffect, useImperativeHandle, useLayoutEffect, useMemo, useRef, useState, type MutableRefObject } from 'react';
import { LeftOutlined, RightOutlined } from '@ant-design/icons';
import type { Segment } from '@/stores/reader';
import type { ComicImage } from '@/types';
import ComicPage, { preloadComic } from './ComicPage';
import type { PagedTarget } from './PagedView';

export interface ComicPagedHandle {
  next: () => void;
  prev: () => void;
  /** 翻到第几格所在的页 */
  goTo: (index: number) => void;
}

interface Props {
  seg: Segment | undefined;
  /** 两页并排 */
  double: boolean;
  /** 从右往左翻（日漫顺序）：屏幕左侧是下一页，双页时右边那页在前 */
  rtl: boolean;
  loggedIn: boolean;
  onRetry: (chapterId: string) => void;
  onLogin: () => void;
  /** 由阅读页写入，这里等图片清单到了再消费 */
  pending: MutableRefObject<PagedTarget | null>;
  /** 当前页的第一格，用来记住位置 */
  onPosition: (chapterId: string, index: number) => void;
  /** 翻过本话第一页或最后一页 */
  onEdge: (dir: 1 | -1) => void;
  /** 用户翻了一页 */
  onTurn: () => void;
  onToggleChrome: () => void;
  /** 下一话开头的几张图，提前取进缓存 */
  preload: string[];
}

const EMPTY: ComicImage[] = [];

/** 清单里没给宽高的图先按这个比例占位，加载后换成实际尺寸 */
const FALLBACK = { width: 2, height: 3 };

/** 把一话的图排成页：单页一格一页；双页时封面和横幅跨页图独占一页，其余两两并排 */
function buildPages(images: ComicImage[], double: boolean): number[][] {
  if (!double) return images.map((_, i) => [i]);
  const wide = (i: number) => images[i].width > images[i].height;
  const pages: number[][] = [];
  for (let i = 0; i < images.length; i++) {
    if (i === 0 || wide(i) || i + 1 >= images.length || wide(i + 1)) pages.push([i]);
    else pages.push([i, ++i]);
  }
  return pages;
}

/** 页漫：一次显示一页（或摊开的两页），整页缩到一屏内；点左右两侧、方向键、空格、滚轮翻页 */
const ComicPagedView = forwardRef<ComicPagedHandle, Props>(function ComicPagedView(props, ref) {
  const { seg, double, rtl, pending } = props;
  const outerRef = useRef<HTMLDivElement>(null);
  const [size, setSize] = useState({ w: window.innerWidth, h: window.innerHeight });
  // 读到哪一格，连同它属于哪一话：换话后旧的序号自动作废
  const [pos, setPos] = useState({ ch: '', idx: 0 });
  // 翻页方向，决定新一页从哪边滑进来
  const [dir, setDir] = useState<1 | -1>(1);
  // 清单里没有宽高的图，加载后记下实际尺寸
  const [natural, setNatural] = useState<Record<string, { width: number; height: number }>>({});
  const propsRef = useRef(props);
  propsRef.current = props;

  const chapterId = seg?.chapter.id || '';
  const ready = seg?.status === 'ready';
  const images = seg?.status === 'ready' ? seg.images : EMPTY;
  const pages = useMemo(() => buildPages(images, double), [images, double]);
  const idx = pos.ch === chapterId ? Math.min(pos.idx, Math.max(0, images.length - 1)) : 0;
  const page = Math.max(0, pages.findIndex((p) => p.includes(idx)));
  const current = pages[page] || [];

  useEffect(() => {
    const el = outerRef.current;
    if (!el) return;
    const ro = new ResizeObserver(() => setSize({ w: el.clientWidth, h: el.clientHeight }));
    ro.observe(el);
    return () => ro.disconnect();
  }, []);

  // 图片清单到了：停到要恢复的那一格，或者（往回翻进上一话时）最后一页
  useLayoutEffect(() => {
    if (!seg || seg.status === 'loading') return;
    const target = pending.current;
    if (target && target.chapterId === seg.chapter.id) {
      pending.current = null;
      setPos({ ch: seg.chapter.id, idx: target.edge === 'last' ? Math.max(0, seg.images.length - 1) : target.para });
    } else {
      setPos((p) => (p.ch === seg.chapter.id ? p : { ch: seg.chapter.id, idx: 0 }));
    }
  }, [seg]); // eslint-disable-line react-hooks/exhaustive-deps

  // 记下当前页的第一格。位置还没恢复（pos 还是上一话的）时不报，免得冲掉要恢复的位置
  const first = current[0] ?? 0;
  useEffect(() => {
    if (ready && images.length && pos.ch === chapterId) propsRef.current.onPosition(chapterId, first);
  }, [ready, images.length, pos.ch, chapterId, first]);

  // 前后两页和下一话的开头提前取好
  useEffect(() => {
    [pages[page + 1], pages[page + 2], pages[page - 1]].forEach((p) => p?.forEach((i) => preloadComic(images[i].url)));
    if (page >= pages.length - 2) props.preload.forEach(preloadComic);
  }, [pages, page, images, props.preload]);

  const turn = (d: 1 | -1) => {
    if (!seg || seg.status === 'loading') return;
    const target = pages[page + d];
    if (!target) {
      propsRef.current.onEdge(d);
      return;
    }
    setDir(d);
    setPos({ ch: chapterId, idx: target[0] });
    propsRef.current.onTurn();
  };

  const goTo = (index: number) => {
    if (!ready || index === idx) return;
    setDir(index > idx ? 1 : -1);
    setPos({ ch: chapterId, idx: Math.min(Math.max(0, index), images.length - 1) });
  };

  useImperativeHandle(ref, () => ({ next: () => turn(1), prev: () => turn(-1), goTo }));

  // 滚轮和触控板：一次手势只翻一页，惯性滚动停下 250ms 后才接受下一次
  const wheelLock = useRef(false);
  const wheelTimer = useRef<number>();
  useEffect(() => () => window.clearTimeout(wheelTimer.current), []);
  const onWheel = (e: React.WheelEvent) => {
    window.clearTimeout(wheelTimer.current);
    wheelTimer.current = window.setTimeout(() => { wheelLock.current = false; }, 250);
    if (wheelLock.current) return;
    const d = Math.abs(e.deltaX) > Math.abs(e.deltaY) ? e.deltaX : e.deltaY;
    if (Math.abs(d) < 8) return;
    wheelLock.current = true;
    turn(d > 0 ? 1 : -1);
  };

  const onSize = useCallback((index: number, width: number, height: number) => {
    if (width && height) setNatural((m) => ({ ...m, [`${chapterId}:${index}`]: { width, height } }));
  }, [chapterId]);

  // 整页缩到一屏内：并排的两页等高相接，像摊开的书
  const dims = current.map((i) => {
    const im = images[i];
    return im.width > 0 && im.height > 0 ? im : natural[`${chapterId}:${i}`] || FALLBACK;
  });
  const ratio = dims.reduce((sum, d) => sum + d.width / d.height, 0);
  const height = ratio ? Math.min(size.h, size.w / ratio) : 0;

  // 屏幕左侧是「上一页」还是「下一页」，取决于阅读方向
  const leftDir: 1 | -1 = rtl ? 1 : -1;
  const zone = (side: 'left' | 'right') => {
    const d = (side === 'left' ? leftDir : -leftDir) as 1 | -1;
    return (
      <button
        className={`comic-zone ${side}`}
        title={d > 0 ? '下一页' : '上一页'}
        onClick={(e) => {
          e.stopPropagation();
          turn(d);
        }}
      >
        <span>{side === 'left' ? <LeftOutlined /> : <RightOutlined />}</span>
      </button>
    );
  };

  return (
    <div
      className="comic-paged"
      ref={outerRef}
      onWheel={onWheel}
      onClick={(e) => {
        if (!(e.target as HTMLElement).closest('button, a')) props.onToggleChrome();
      }}
    >
      {seg?.status === 'loading' && <div className="comic-skeleton" />}
      {seg?.status === 'error' && (
        <div className="reader-seg-status error">
          <p>{seg.error || '本话加载失败'}</p>
          <div className="reader-seg-actions">
            <button onClick={() => props.onRetry(seg.chapter.id)}>重试</button>
            {!props.loggedIn && <button onClick={props.onLogin}>登录</button>}
          </div>
        </div>
      )}
      {current.length > 0 && (
        <div
          key={`${chapterId}:${first}:${double}`}
          className={`comic-spread${rtl ? ' rtl' : ''}`}
          style={{ ['--comic-from' as string]: `${dir * leftDir * -14}px` }}
        >
          {current.map((i, k) => (
            <ComicPage
              key={i}
              image={images[i]}
              chapterId={chapterId}
              index={i}
              eager
              onSize={onSize}
              style={{ width: Math.floor(height * dims[k].width / dims[k].height), height: Math.floor(height), aspectRatio: 'auto' }}
            />
          ))}
        </div>
      )}
      {seg && <div className="comic-toast" key={chapterId}>{seg.chapter.title}</div>}
      {zone('left')}
      {zone('right')}
    </div>
  );
});

export default ComicPagedView;

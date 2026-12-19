import { memo, useEffect, useRef, useState, type CSSProperties } from 'react';
import type { ComicImage } from '@/types';

/** 加载失败后自动再试几次，还不行才显示重试按钮 */
const AUTO_RETRY = 2;

const preloaded = new Set<string>();

/** 提前把图片取进浏览器缓存：页漫翻到下一页、下一话时直接出图 */
export function preloadComic(url: string) {
  if (!url || preloaded.has(url)) return;
  preloaded.add(url);
  const im = new window.Image();
  im.referrerPolicy = 'no-referrer';
  im.src = url;
}

/** 漫画的一格。外层是锚点（data-para 是图的序号），按宽高比先占好位置，恢复阅读位置时不跳；
 *  图片到达前显示带页码的骨架，到达后淡入，失败可重试。
 *  条漫里离视口还远的图先不加载（lazy），页漫由父组件直接要求加载（eager） */
const ComicPage = memo(function ComicPage({ image, chapterId, index, eager = false, style, onSize }: {
  image: ComicImage;
  chapterId: string;
  index: number;
  eager?: boolean;
  style?: CSSProperties;
  /** 清单里没给宽高的图，加载后报告实际尺寸 */
  onSize?: (index: number, width: number, height: number) => void;
}) {
  const ref = useRef<HTMLDivElement>(null);
  const [near, setNear] = useState(eager);
  const [state, setState] = useState<'loading' | 'ready' | 'error'>('loading');
  const [attempt, setAttempt] = useState(0);
  const retryTimer = useRef<number>();
  const sized = image.width > 0 && image.height > 0;

  // 离视口两三屏时开始加载，滚到时多半已经好了
  useEffect(() => {
    const el = ref.current;
    if (near || !el) return;
    if (eager) {
      setNear(true);
      return;
    }
    const io = new IntersectionObserver((entries) => {
      if (entries.some((e) => e.isIntersecting)) setNear(true);
    }, { root: el.closest('.reader-body'), rootMargin: '150% 0px 300% 0px' });
    io.observe(el);
    return () => io.disconnect();
  }, [eager, near]);

  useEffect(() => () => window.clearTimeout(retryTimer.current), []);

  const retry = () => {
    setState('loading');
    setAttempt((n) => n + 1);
  };

  return (
    <div
      ref={ref}
      className={`reader-comic reader-anchor ${state}${sized ? ' sized' : ''}`}
      data-ch={chapterId}
      data-para={index}
      style={{ ...(sized && { aspectRatio: `${image.width} / ${image.height}` }), ...style }}
    >
      {state === 'loading' && <div className="comic-ph">{index + 1}</div>}
      {state === 'error' && (
        <div className="comic-ph error">
          <span>第 {index + 1} 格没加载出来</span>
          <button onClick={retry}>重试</button>
        </div>
      )}
      {near && state !== 'error' && (
        <img
          key={attempt}
          src={image.url}
          alt=""
          draggable={false}
          referrerPolicy="no-referrer"
          onLoad={(e) => {
            setState('ready');
            if (!sized) onSize?.(index, e.currentTarget.naturalWidth, e.currentTarget.naturalHeight);
          }}
          onError={() => {
            if (attempt < AUTO_RETRY) retryTimer.current = window.setTimeout(() => setAttempt((n) => n + 1), 800 * (attempt + 1));
            else setState('error');
          }}
        />
      )}
    </div>
  );
});

export default ComicPage;

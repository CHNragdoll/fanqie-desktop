import { useEffect, useRef, useState } from 'react';
import * as api from '@/services/api';
import type { Book, ChannelSection } from '@/types';
import { readCountText } from './format';

// 频道各版块共用的小件：封面、书目信息、榜单数据、横向书架滚动

// 排行榜版块：榜首加名次列表共 10 本，展开后显示子榜全部
const RANK_PREVIEW = 10;

export function Cover({ book, className }: { book: Book; className?: string }) {
  return (
    <div className={`ch-cover ${className || ''}`}>
      <img
        src={book.cover || undefined}
        alt={book.title}
        loading="lazy"
        onError={(e) => {
          (e.target as HTMLImageElement).style.visibility = 'hidden';
        }}
      />
    </div>
  );
}

export function metaOf(book: Book) {
  return [book.author, book.category, readCountText(book.readCount)].filter(Boolean).join(' · ');
}

export const pad2 = (n: number) => String(n).padStart(2, '0');

/** 带子榜版块的数据：切子榜、展开完整榜单 */
export function useRankList(tab: number, section: ChannelSection) {
  const [algo, setAlgo] = useState(section.ranks[0].algo);
  // 子榜书单：第一个子榜先用频道接口带来的书，切过去的子榜按需拉
  const [lists, setLists] = useState<Record<number, Book[]>>({});
  const [loading, setLoading] = useState(false);
  const [error, setError] = useState('');
  const [expanded, setExpanded] = useState(false);
  const books = lists[algo] || (algo === section.ranks[0].algo ? section.books : []);

  const pick = (next: number) => {
    setAlgo(next);
    setExpanded(false);
    setError('');
    if (lists[next] || next === section.ranks[0].algo) return;
    setLoading(true);
    api
      .channelRank(tab, section.id, next)
      .then((list) => setLists((s) => ({ ...s, [next]: list })))
      .catch((e: Error) => setError(e.message || '加载失败'))
      .finally(() => setLoading(false));
  };

  // 展开时第一个子榜也换成完整的 30 本
  const expand = () => {
    setExpanded(true);
    if (lists[algo]) return;
    setLoading(true);
    api
      .channelRank(tab, section.id, algo)
      .then((list) => list.length && setLists((s) => ({ ...s, [algo]: list })))
      .finally(() => setLoading(false));
  };

  const [top, ...rest] = books;
  const shown = expanded ? rest : rest.slice(0, RANK_PREVIEW - 1);
  return { algo, books, top: top as Book | undefined, shown, loading, error, expanded, pick, expand };
}

/** 横向书架：记录是否滚到两端，按钮整屏翻动 */
export function useTrack(count: number) {
  const trackRef = useRef<HTMLDivElement>(null);
  const [edge, setEdge] = useState({ start: true, end: false });

  const update = () => {
    const el = trackRef.current;
    if (!el) return;
    setEdge({ start: el.scrollLeft <= 4, end: el.scrollLeft + el.clientWidth >= el.scrollWidth - 4 });
  };
  useEffect(update, [count]);

  const page = (dir: 1 | -1) => {
    const el = trackRef.current;
    if (el) el.scrollBy({ left: dir * el.clientWidth * 0.9, behavior: 'smooth' });
  };
  return { trackRef, edge, update, page };
}

export const reducedMotion = () => window.matchMedia('(prefers-reduced-motion: reduce)').matches;

/**
 * 展台轮播：当前第几本、正从哪一本换过来、定时自动换下一本。
 * hold 为真时不自动换（片头期间）；from >= 0 表示过渡动画还在放，放完调 settle
 */
export function useCarousel(count: number, interval: number, hold = false) {
  // n 用来给每次过渡的元素换 key 重播动画
  const [st, setSt] = useState({ i: 0, from: -1, dir: 1 as 1 | -1, n: 0 });
  const [paused, setPaused] = useState(false);
  const thumbsRef = useRef<HTMLDivElement>(null);

  const go = (next: number, dir: 1 | -1) => {
    const i = (next + count) % count;
    if (i === st.i) return;
    setSt({ i, from: reducedMotion() ? -1 : st.i, dir, n: st.n + 1 });
  };
  const settle = () => setSt((s) => ({ ...s, from: -1 }));

  // 悬停时不自动换；用户手动换过也会重新计时
  useEffect(() => {
    if (paused || hold) return;
    const t = window.setTimeout(() => go(st.i + 1, 1), interval);
    return () => window.clearTimeout(t);
  }, [st.i, paused, hold]); // eslint-disable-line react-hooks/exhaustive-deps

  // 当前缩略图滚进可视区（只横向滚缩略图那一排，不带着整页跳）
  useEffect(() => {
    const row = thumbsRef.current;
    const el = row?.children[st.i] as HTMLElement | undefined;
    if (!row || !el) return;
    const left = el.offsetLeft - row.offsetLeft;
    if (left < row.scrollLeft || left + el.offsetWidth > row.scrollLeft + row.clientWidth) {
      row.scrollTo({ left: left - row.clientWidth / 2 + el.offsetWidth / 2, behavior: 'smooth' });
    }
  }, [st.i]);

  const hover = { onMouseEnter: () => setPaused(true), onMouseLeave: () => setPaused(false) };
  return { ...st, go, settle, paused, hover, thumbsRef };
}

import { useEffect, useRef, useState, type RefObject } from 'react';
import { Select } from 'antd';
import {
  CaretRightFilled, CloseOutlined, LoadingOutlined, PauseOutlined, StepBackwardFilled, StepForwardFilled,
} from '@ant-design/icons';
import type { AudioTimepoint, AudioTone } from '@/types';
import { useReader } from '@/stores/reader';
import * as api from '@/services/api';

const TITLE_PARA = 10000;
const RATES = [0.75, 1, 1.25, 1.5, 2, 2.5, 3];
const TONE_KEY = 'fq-audio-tone';
const RATE_KEY = 'fq-audio-rate';
/** 播放中鼠标静止多久后收起听书条 */
const HIDE_DELAY = 3000;
/** 收起后鼠标移到窗口底部这么高的区域内就叫出来，和阅读页工具栏一致 */
const REVEAL_ZONE = 72;

const loadStr = (key: string) => {
  try { return localStorage.getItem(key) || ''; } catch { return ''; }
};
const load = (key: string) => Number(loadStr(key)) || 0;
const keep = (key: string, v: number | string) => {
  try { localStorage.setItem(key, String(v)); } catch { /* 存不了就算了 */ }
};
const clock = (s: number) => {
  if (!isFinite(s)) return '--:--';
  const m = Math.floor(s / 60);
  return `${m}:${String(Math.floor(s % 60)).padStart(2, '0')}`;
};

/** 阅读页的听书条：番茄服务端合成的 AI 朗读，按时间轴高亮正在读的段落，读完自动接下一章 */
export default function AudioBar({ bookId, bookTitle, rootRef, start, onFollow, onRevealEl, onClose }: {
  bookId: string;
  bookTitle: string;
  /** 阅读页容器：滚动模式在里面找 .reader-body 滚动，翻页模式在里面找 .reader-page-view 判断可见 */
  rootRef: RefObject<HTMLDivElement>;
  /** 从哪章第几段（段评同款 idx）开始听 */
  start: { chapterId: string; para: number };
  /** 读到的章节变化时，让阅读页同步过去 */
  onFollow: (chapterId: string) => void;
  /** 翻页模式的跟读：把这段翻到可见页；滚动模式不传，直接滚容器 */
  onRevealEl?: (el: HTMLElement) => void;
  onClose: () => void;
}) {
  const audioRef = useRef<HTMLAudioElement>(new Audio());
  const [tones, setTones] = useState<AudioTone[] | null>(null);
  const [toneKey, setToneKey] = useState('');
  const [rate, setRate] = useState(() => (RATES.includes(load(RATE_KEY)) ? load(RATE_KEY) : 1));
  const [chapterId, setChapterId] = useState(start.chapterId);
  const [loading, setLoading] = useState(true);
  const [playing, setPlaying] = useState(false);
  const [time, setTime] = useState({ cur: 0, total: NaN });
  const [error, setError] = useState('');
  // 自动收起：只在播放中、鼠标不在条上、没开下拉框时生效；暂停或出错一直显示
  const [hidden, setHidden] = useState(false);
  const [hover, setHover] = useState(false);
  const [menuOpen, setMenuOpen] = useState(false);
  const autoHide = playing && !error && !hover && !menuOpen;

  const pointsRef = useRef<AudioTimepoint[]>([]);
  // 当前高亮的段落，以及正在读的章和段
  const hlRef = useRef<HTMLElement | null>(null);
  const posRef = useRef({ chapterId: start.chapterId, para: start.para });
  // 换章、换音色时作废还在路上的请求
  const tokenRef = useRef(0);
  // 最新音色和起点：双击切段的 effect 从 ref 取音色，避免依赖 toneKey 导致换音色时重复播放；
  // 音色加载完从 ref 取起点，加载期间双击换的起点不会丢
  const toneKeyRef = useRef(toneKey);
  toneKeyRef.current = toneKey;
  const startRef = useRef(start);
  startRef.current = start;
  // 换音源续播时用：最新语速，以及播到第几秒（出错后 audio.currentTime 不一定可靠）
  const rateRef = useRef(rate);
  rateRef.current = rate;
  const timeRef = useRef(0);

  const chapters = useReader((s) => s.chapters);
  const chapter = chapters.find((c) => c.id === chapterId);

  const clearHighlight = () => {
    hlRef.current?.classList.remove('reader-listening');
    hlRef.current = null;
  };

  /** 滚动模式的滚动容器；翻页模式没有它，正文按栏排在一页里 */
  const bodyOf = (root: HTMLElement) => root.querySelector<HTMLElement>('.reader-body');

  /** 读者是否在跟着听：没有高亮段，或高亮段还在可见范围内 */
  const following = () => {
    const root = rootRef.current;
    const el = hlRef.current;
    if (!root || !el) return true;
    const body = bodyOf(root);
    // 翻页模式只渲染当前章：高亮段不在页面上，要看读者是不是翻去了别的章
    if (!el.isConnected) return !!body || useReader.getState().currentId === posRef.current.chapterId;
    const view = (body ?? root.querySelector<HTMLElement>('.reader-page-view'))?.getBoundingClientRect();
    if (!view) return true;
    const r = el.getBoundingClientRect();
    // 滚动模式上下判断，翻页模式左右分栏，判断横向是否露出来
    return body
      ? r.bottom > view.top && r.top < view.bottom
      : r.right > view.left && r.left < view.right;
  };

  /** 高亮正在读的段落；读者在跟读时滚到视口上部，翻页模式翻到它所在的页 */
  const highlight = (chId: string, para: number) => {
    posRef.current = { chapterId: chId, para };
    const root = rootRef.current;
    const seg = useReader.getState().segments.find((g) => g.chapter.id === chId);
    if (!root || !seg) return clearHighlight();
    const i = para === TITLE_PARA ? -1 : seg.paraIdx.indexOf(para);
    const scope = root.querySelector<HTMLElement>(`[data-seg="${CSS.escape(chId)}"]`);
    const el = para === TITLE_PARA
      ? scope?.querySelector<HTMLElement>('.reader-chapter-title')
      : i >= 0 ? scope?.querySelector<HTMLElement>(`.reader-para[data-para="${i}"]`) : null;
    if (!el || el === hlRef.current) return;
    const follow = following();
    clearHighlight();
    el.classList.add('reader-listening');
    hlRef.current = el;
    if (!follow) return;
    const body = bodyOf(root);
    if (!body) return onRevealEl?.(el);
    const view = body.getBoundingClientRect();
    const r = el.getBoundingClientRect();
    if (r.top < view.top + 40 || r.bottom > view.bottom - 80) {
      body.scrollBy({ top: r.top - view.top - body.clientHeight * 0.3, behavior: 'smooth' });
    }
  };

  /** 播放某章，从指定段落开始 */
  const playChapter = async (chId: string, para: number, tone: string) => {
    const token = ++tokenRef.current;
    const audio = audioRef.current;
    audio.pause();
    posRef.current = { chapterId: chId, para };
    setChapterId(chId);
    setLoading(true);
    setError('');
    setTime({ cur: 0, total: NaN });
    // 真人主播的音频和段落时间一次拿到；AI 朗读分两个接口，时间轴拿不到也能播
    const fetchSource = () => (tone.startsWith('abook:')
      ? api.audioNarration(bookId, chId, tone.slice(6))
      : Promise.all([
        api.audioPlayInfo(chId, Number(tone)),
        api.audioTimepoints(bookId, chId, Number(tone)).catch(() => [] as AudioTimepoint[]),
      ]).then(([info, pts]) => ({ ...info, points: pts })));
    try {
      const { url, backupUrl, points } = await fetchSource();
      if (token !== tokenRef.current) return;
      pointsRef.current = points;
      const from = para > 0 ? points.find((p) => p.para !== TITLE_PARA && p.para >= para) : undefined;
      timeRef.current = from ? from.start / 1000 : 0;
      /** 换音源后从 at 秒接着播 */
      const load = (src: string, at: number) => {
        audio.onloadedmetadata = () => {
          if (at > 0 && token === tokenRef.current) audio.currentTime = at;
          audio.onloadedmetadata = null;
        };
        audio.src = src;
        audio.playbackRate = rateRef.current;
      };
      // 播放中途断流（网络抖动、CDN 断开）：先换备用地址，再重新拿一次地址，都从断开的位置续播
      let backup = backupUrl;
      let refetched = false;
      audio.onerror = async () => {
        if (token !== tokenRef.current) return;
        const at = timeRef.current;
        const why = `听书音频出错 章节 ${chId} 音色 ${tone} 位置 ${Math.round(at)}s code=${audio.error?.code ?? '?'}`;
        setLoading(true);
        if (backup) {
          api.log(`${why}，换备用地址`).catch(() => {});
          load(backup, at);
          backup = '';
          audio.play().catch(() => {});
          return;
        }
        if (!refetched) {
          refetched = true;
          api.log(`${why}，重新获取地址`).catch(() => {});
          try {
            const fresh = await fetchSource();
            if (token !== tokenRef.current) return;
            backup = fresh.backupUrl;
            load(fresh.url, at);
            audio.play().catch(() => {});
            return;
          } catch (e) {
            if (token !== tokenRef.current) return;
            api.log(`重新获取听书地址失败：${e instanceof Error ? e.message : e}`).catch(() => {});
          }
        } else {
          api.log(`${why}，已放弃`).catch(() => {});
        }
        setLoading(false);
        setError('音频加载失败');
      };
      load(url, timeRef.current);
      await audio.play();
    } catch (e) {
      if (token !== tokenRef.current) return;
      setLoading(false);
      // 加载中点了暂停，play() 会被打断，不算出错；
      // 音源解不了（有的主地址是 MP4 封装的 MP3）交给 onerror 换备用地址，备用也失败才报错
      if (e instanceof DOMException && (e.name === 'AbortError' || e.name === 'NotSupportedError')) return;
      const msg = e instanceof Error ? e.message.replace(/^Error invoking remote method '[^']+': (Error: )?/, '') : '播放失败';
      api.log(`听书播放失败 章节 ${chId} 音色 ${tone}：${msg}`).catch(() => {});
      setError(msg);
    }
  };

  const step = (delta: number) => {
    const list = useReader.getState().chapters;
    const next = list[list.findIndex((c) => c.id === posRef.current.chapterId) + delta];
    if (!next) return false;
    // 读者跟着听时同步阅读页；章节已预加载不等于已经显示
    if (following()) onFollow(next.id);
    clearHighlight();
    playChapter(next.id, 0, toneKey);
    return true;
  };

  const toggle = () => {
    const audio = audioRef.current;
    if (error) playChapter(posRef.current.chapterId, posRef.current.para, toneKey);
    else if (audio.paused) audio.play().catch(() => {});
    else audio.pause();
  };

  // 每次渲染都换上最新的闭包，音频事件里拿到的就是当前状态
  const handlers = useRef({ step, toggle, highlight });
  handlers.current = { step, toggle, highlight };
  // 先拿本书的音色，再开始播放
  useEffect(() => {
    let alive = true;
    api.audioTones(bookId).then((list) => {
      if (!alive) return;
      setTones(list);
      if (!list.length) {
        setLoading(false);
        setError('这本书暂不支持听书');
        return;
      }
      // 默认用 AI 朗读：主播通常比连载慢，最新几章往往还没录
      const saved = loadStr(TONE_KEY);
      const tone = list.find((t) => t.key === saved) || list.find((t) => t.kind === 'tts') || list[0];
      setToneKey(tone.key);
      playChapter(startRef.current.chapterId, startRef.current.para, tone.key);
    }).catch((e) => {
      if (!alive) return;
      setTones([]);
      setLoading(false);
      setError(e instanceof Error ? e.message : '获取音色失败');
    });
    return () => { alive = false; };
  }, [bookId]); // eslint-disable-line react-hooks/exhaustive-deps

  // 双击切段：从新段落重新播放。音色还没就绪（首次加载中、没有音色或加载失败）时不播，
  // 交给上面的音色加载流程读 startRef；这样 StrictMode 下 effect 多跑一次也不会用空音色发请求
  useEffect(() => {
    if (!toneKeyRef.current) return;
    playChapter(start.chapterId, start.para, toneKeyRef.current);
  }, [start]); // eslint-disable-line react-hooks/exhaustive-deps

  useEffect(() => {
    const audio = audioRef.current;
    const onTime = () => {
      if (audio.currentTime > 0) timeRef.current = audio.currentTime;
      const ms = audio.currentTime * 1000;
      setTime({ cur: audio.currentTime, total: audio.duration });
      const p = pointsRef.current.find((t) => ms >= t.start && ms < t.end);
      if (p) handlers.current.highlight(posRef.current.chapterId, p.para);
    };
    const onPlay = () => { setPlaying(true); setLoading(false); };
    const onPause = () => setPlaying(false);
    const onWait = () => setLoading(true);
    const onEnded = () => {
      if (!handlers.current.step(1)) { setPlaying(false); clearHighlight(); }
    };
    audio.addEventListener('timeupdate', onTime);
    audio.addEventListener('playing', onPlay);
    audio.addEventListener('pause', onPause);
    audio.addEventListener('waiting', onWait);
    audio.addEventListener('ended', onEnded);

    // 键盘媒体键、控制中心
    const ms = navigator.mediaSession;
    ms?.setActionHandler('play', () => handlers.current.toggle());
    ms?.setActionHandler('pause', () => handlers.current.toggle());
    ms?.setActionHandler('previoustrack', () => handlers.current.step(-1));
    ms?.setActionHandler('nexttrack', () => handlers.current.step(1));

    return () => {
      tokenRef.current++;
      audio.pause();
      audio.removeAttribute('src');
      audio.removeEventListener('timeupdate', onTime);
      audio.removeEventListener('playing', onPlay);
      audio.removeEventListener('pause', onPause);
      audio.removeEventListener('waiting', onWait);
      audio.removeEventListener('ended', onEnded);
      (['play', 'pause', 'previoustrack', 'nexttrack'] as const).forEach((a) => ms?.setActionHandler(a, null));
      if (ms) ms.metadata = null;
      clearHighlight();
    };
  }, []);

  useEffect(() => {
    if (navigator.mediaSession && chapter) {
      navigator.mediaSession.metadata = new MediaMetadata({ title: chapter.title, artist: bookTitle, album: bookTitle });
    }
  }, [chapter, bookTitle]);

  useEffect(() => {
    setHidden(false);
    if (!autoHide) return;
    let shown = true;
    let timer = 0;
    const show = () => {
      if (!shown) setHidden(false);
      shown = true;
      clearTimeout(timer);
      timer = window.setTimeout(() => { shown = false; setHidden(true); }, HIDE_DELAY);
    };
    // 显示着鼠标一动就重新计时；收起后只在移到底部时叫出来，读正文时晃鼠标不打扰
    const onMove = (e: MouseEvent) => {
      if (shown || e.clientY > window.innerHeight - REVEAL_ZONE) show();
    };
    show();
    window.addEventListener('mousemove', onMove);
    window.addEventListener('pointerdown', show, true);
    return () => {
      clearTimeout(timer);
      window.removeEventListener('mousemove', onMove);
      window.removeEventListener('pointerdown', show, true);
    };
  }, [autoHide]);

  const changeTone = (key: string) => {
    setToneKey(key);
    keep(TONE_KEY, key);
    playChapter(posRef.current.chapterId, posRef.current.para, key);
  };

  // 下拉框里分成真人主播和 AI 朗读两组
  const toneGroups = ([['narrator', '真人主播'], ['tts', 'AI 朗读']] as const)
    .map(([kind, label]) => ({
      label,
      title: label,
      options: (tones || []).filter((t) => t.kind === kind)
        .map((t) => ({ value: t.key, label: t.title })),
    }))
    .filter((g) => g.options.length);
  const toneDesc = Object.fromEntries((tones || []).map((t) => [t.key, t.description]));

  const changeRate = (v: number) => {
    setRate(v);
    keep(RATE_KEY, v);
    audioRef.current.playbackRate = v;
  };

  const idx = chapters.findIndex((c) => c.id === chapterId);

  return (
    <div
      className={`audio-bar${hidden ? ' hidden' : ''}`}
      onMouseEnter={() => setHover(true)}
      onMouseLeave={() => setHover(false)}
    >
      <button className="audio-btn" title="上一章" disabled={idx <= 0} onClick={() => step(-1)}>
        <StepBackwardFilled />
      </button>
      <button className="audio-btn audio-play" title={playing ? '暂停' : '播放'} onClick={toggle} disabled={!tones?.length}>
        {loading ? <LoadingOutlined /> : playing ? <PauseOutlined /> : <CaretRightFilled />}
      </button>
      <button className="audio-btn" title="下一章" disabled={idx < 0 || idx >= chapters.length - 1} onClick={() => step(1)}>
        <StepForwardFilled />
      </button>
      <div className="audio-info">
        <div className="audio-title">{chapter?.title || ''}</div>
        <div className={`audio-sub${error ? ' error' : ''}`}>
          {error || `${clock(time.cur)} / ${clock(time.total)}`}
        </div>
      </div>
      {!!tones?.length && (
        <Select
          size="small"
          variant="borderless"
          className="audio-select"
          popupMatchSelectWidth={false}
          value={toneKey}
          onChange={changeTone}
          onOpenChange={setMenuOpen}
          options={toneGroups}
          optionRender={(o) => (
            <div className="audio-tone-option">
              <span>{o.label}</span>
              {toneDesc[o.value as string] && <span className="audio-tone-desc">{toneDesc[o.value as string]}</span>}
            </div>
          )}
        />
      )}
      <Select
        size="small"
        variant="borderless"
        className="audio-select"
        popupMatchSelectWidth={false}
        value={rate}
        onChange={changeRate}
        onOpenChange={setMenuOpen}
        options={RATES.map((r) => ({ value: r, label: `${r}x` }))}
      />
      <button className="audio-btn" title="关闭听书" onClick={onClose}>
        <CloseOutlined />
      </button>
    </div>
  );
}

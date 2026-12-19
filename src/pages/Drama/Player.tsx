import { useEffect, useLayoutEffect, useMemo, useRef, useState } from 'react';
import { useLocation, useNavigate, useParams } from 'react-router-dom';
import * as api from '@/services/api';
import type { DramaPlayInfo, DramaSeries, DramaStream, DramaSummary } from '@/types';
import {
  bigNum, clamp, dmText, fmtTime, layoutTitle, readPrefs, readProgress, savePrefs, saveProgress, toCn,
  type DramaPrefs,
} from './util';
import './drama.css';

const RATES = [0.75, 1, 1.25, 1.5, 2];
const HOT_LIKE = 100, HOT_PLUS = 30, TOP_LIKE = 1000; // 带数字尾标的门槛；垫薄底的门槛（每集最多 3 条）
const QUAL_NAME: Record<string, string> = { '1080p': '高清', '720p': '准高清', '540p': '标清', '480p': '标清', '360p': '流畅' };

type Dm = { t: number; text: string; like: number; plus: number; top: boolean; lane: number; w0: number; w: number; el: HTMLDivElement | null };
type Menu = '' | 'rate' | 'q' | 'dm';

/** 有同档用同档，没有取不高于偏好的最高一档，再没有取最低一档 */
function pickStream(streams: DramaStream[], pref: string): DramaStream | undefined {
  const h = (s: DramaStream) => parseInt(s.definition) || s.height;
  const want = parseInt(pref) || 720;
  return (
    streams.find((s) => s.definition === pref) ||
    streams.filter((s) => h(s) <= want).sort((a, b) => h(b) - h(a))[0] ||
    streams[streams.length - 1]
  );
}

const Icon = {
  play: <path d="M7 4.5v15l13-7.5z" />,
  pause: <path d="M7 5h3.6v14H7zM13.4 5H17v14h-3.6z" />,
  next: <path d="M5 5v14l10-7zM17 5h2.4v14H17z" />,
  vol: <><path d="M4 9.5v5h3.5L12 18V6L7.5 9.5z" /><path d="M16 9a4 4 0 010 6M18.5 6.5a8 8 0 010 11" /></>,
  mute: <><path d="M4 9.5v5h3.5L12 18V6L7.5 9.5z" /><path d="M16 9.5l5 5M21 9.5l-5 5" /></>,
  list: <path d="M5 6h3v3H5zM10.5 6h3v3h-3zM16 6h3v3h-3zM5 11.5h3v3H5zM10.5 11.5h3v3h-3zM16 11.5h3v3h-3z" />,
  full: <path d="M4 9V4h5M20 9V4h-5M4 15v5h5M20 15v5h-5" />,
  fullExit: <path d="M9 4v5H4M15 4v5h5M9 20v-5H4M15 20v-5h5" />,
  page: <><rect x="3" y="5" width="18" height="14" rx="2" /><path d="M7.5 11V9h2.5M16.5 13v2H14" /></>,
  pageExit: <><rect x="3" y="5" width="18" height="14" rx="2" /><path d="M10 9v2H7.5M14 15v-2h2.5" /></>,
};

export default function DramaPlayer() {
  const { seriesId = '' } = useParams();
  const nav = useNavigate();
  const summary = (useLocation().state as { summary?: DramaSummary } | null)?.summary;

  const [series, setSeries] = useState<DramaSeries | null>(null);
  const [loadErr, setLoadErr] = useState('');
  const [cur, setCur] = useState(-1);
  const [info, setInfo] = useState<DramaPlayInfo | null>(null);
  const [playErr, setPlayErr] = useState('');
  const [retry, setRetry] = useState(0);
  const [prefs, setPrefsState] = useState(readPrefs);
  const [seen, setSeen] = useState<Set<string>>(() => new Set());
  const [paused, setPaused] = useState(true);
  const [ready, setReady] = useState(false);
  const [muted, setMuted] = useState(false);
  const [rate, setRate] = useState(1);
  const [time, setTime] = useState({ t: 0, d: 0, buf: 0 });
  // 网页全屏只在窗口里铺满；全屏同时进系统全屏。两种都是沉浸态
  const [full, setFull] = useState<'' | 'page' | 'screen'>('');
  const imm = full !== '';
  const [drawer, setDrawer] = useState(false);
  const [idle, setIdle] = useState(false);
  const [menu, setMenu] = useState<Menu>('');
  const [keys, setKeys] = useState(false);
  const [descOpen, setDescOpen] = useState(false);
  const [tier, setTier] = useState<'' | 'compact' | 'narrow'>('');
  const [anim, setAnim] = useState('');
  const [card, setCard] = useState(0);
  const [osd, setOsd] = useState({ text: '', show: false });
  const [cancelNext, setCancelNext] = useState(false);
  const [cors, setCors] = useState(true);
  const [tip, setTip] = useState<{ n: number; x: number } | null>(null);

  const dpRef = useRef<HTMLElement>(null);
  const videoRef = useRef<HTMLVideoElement>(null);
  const screenRef = useRef<HTMLElement>(null);
  const ambRef = useRef<HTMLCanvasElement>(null);
  const dmRef = useRef<HTMLDivElement>(null);
  const infoRef = useRef<HTMLElement>(null);
  const tvRef = useRef<HTMLSpanElement>(null);
  const scrollRef = useRef<HTMLDivElement>(null);
  const gridRef = useRef<HTMLDivElement>(null);
  const dmList = useRef<Dm[]>([]);
  const geomKey = useRef('');
  /** 加载完元数据后跳到的位置，和要不要接着播 */
  const startAt = useRef(0);
  const wantPlay = useRef(true);
  const switching = useRef(false);
  const lastSave = useRef(0);
  const osdTimer = useRef(0);
  const idleTimer = useRef(0);
  const clickTimer = useRef(0);

  const episodes = series?.episodes || [];
  const total = episodes.length || summary?.episodeCount || 0;
  const ep = cur >= 0 ? episodes[cur] : undefined;
  const title = series?.title || summary?.title || '';
  const stream = useMemo(() => (info ? pickStream(info.streams, prefs.quality) : undefined), [info, prefs.quality]);
  const land = stream ? stream.width > stream.height : ep ? !ep.vertical : summary ? !summary.vertical : false;
  const cols = useMemo(() => layoutTitle(title), [title]);

  // 事件回调里要读最新状态（窗口级监听只挂一次）
  const live = useRef({ series, cur, seen, paused, menu, drawer, imm, full });
  live.current = { series, cur, seen, paused, menu, drawer, imm, full };

  const setPrefs = (patch: Partial<DramaPrefs>) =>
    setPrefsState((p) => {
      const next = { ...p, ...patch };
      savePrefs(next);
      return next;
    });
  const setDm = (patch: Partial<DramaPrefs['dm']>) =>
    setPrefsState((p) => {
      const next = { ...p, dm: { ...p.dm, ...patch } };
      savePrefs(next);
      return next;
    });

  const flash = (text: string) => {
    setOsd({ text, show: true });
    clearTimeout(osdTimer.current);
    osdTimer.current = window.setTimeout(() => setOsd((o) => ({ ...o, show: false })), 900);
  };

  const persist = () => {
    const { series: s, cur: c, seen: sn } = live.current;
    const v = videoRef.current;
    if (!s || c < 0) return;
    const e = s.episodes[c];
    const t = v && v.duration && v.currentTime < v.duration - 3 ? v.currentTime : 0;
    saveProgress({
      id: s.id, title: s.title, cover: s.cover || summary?.cover || '', total: s.episodeCount,
      videoId: e.videoId, ep: c + 1, t, seen: [...sn], at: Date.now(),
    });
    lastSave.current = Date.now();
  };

  /* ── 剧集详情：从上次看到的那集接着看 ── */
  useEffect(() => {
    let off = false;
    setSeries(null);
    setLoadErr('');
    api
      .dramaSeries(seriesId)
      .then((s) => {
        if (off) return;
        const p = readProgress().find((x) => x.id === s.id);
        const i = p ? s.episodes.findIndex((e) => e.videoId === p.videoId) : -1;
        startAt.current = i >= 0 ? p!.t : 0;
        setSeen(new Set(p?.seen || []));
        setSeries(s);
        setCur(Math.max(0, i));
        setCard((k) => k + 1);
      })
      .catch((e: Error) => !off && setLoadErr(e.message));
    return () => {
      off = true;
    };
  }, [seriesId]);

  /* ── 分集播放信息 ── */
  useEffect(() => {
    if (!ep) return;
    let off = false;
    setInfo(null);
    setPlayErr('');
    setReady(false);
    api
      .dramaPlayInfo(ep.videoId)
      .then((i) => {
        if (off) return;
        if (!i.streams.length) setPlayErr('这一集暂时没有可播放的片源');
        setInfo(i);
      })
      .catch((e: Error) => !off && setPlayErr(e.message));
    return () => {
      off = true;
    };
  }, [ep?.videoId, retry]); // eslint-disable-line react-hooks/exhaustive-deps

  // 切集和离开页面时记一次进度
  useEffect(() => {
    if (ep) persist();
  }, [ep?.videoId, seen]); // eslint-disable-line react-hooks/exhaustive-deps
  useEffect(() => () => persist(), []); // eslint-disable-line react-hooks/exhaustive-deps

  /* ── 弹幕：一集的全部拉下来，按时间排好 ── */
  useEffect(() => {
    dmList.current.forEach((d) => d.el?.remove());
    dmList.current = [];
    geomKey.current = '';
    if (!ep || !series) return;
    let off = false;
    const commit = (raw: { t: number; text: string; like: number; plus: number }[]) => {
      dmList.current.forEach((d) => d.el?.remove());
      const tops = new Set(raw.filter((d) => d.like >= TOP_LIKE).sort((a, b) => b.like - a.like).slice(0, 3));
      dmList.current = [...raw]
        .sort((a, b) => a.t - b.t)
        .map((d) => ({ ...d, top: tops.has(d), lane: -1, w0: 0, w: 0, el: null }));
      geomKey.current = '';
    };
    // 每拉到一页就先用上；后面某页失败也不丢前面的
    (async () => {
      const dur = ep.duration * 1000 + 1000;
      let start = 0, cursor = '';
      const raw: { t: number; text: string; like: number; plus: number }[] = [];
      for (let i = 0; i < 40; i++) {
        const page = await api.dramaDanmaku(series.id, ep.videoId, start, dur, cursor);
        if (off) return;
        for (const d of page.items) {
          const text = dmText(d.text);
          if (text) raw.push({ t: d.offsetMs / 1000, text, like: d.likes, plus: d.plusOnes });
        }
        commit(raw);
        if (!page.hasMore || (page.nextMs <= start && page.cursor === cursor)) break;
        start = page.nextMs;
        cursor = page.cursor;
      }
    })().catch(() => {});
    return () => {
      off = true;
    };
  }, [ep?.videoId, series?.id]); // eslint-disable-line react-hooks/exhaustive-deps

  /* ── 弹幕引擎：位置直接由 currentTime 算，暂停、拖动、倍速都不用单独处理 ── */
  const dmPrefs = useRef(prefs.dm);
  dmPrefs.current = prefs.dm;
  useEffect(() => {
    let raf = 0;
    const G = { left: 0, width: 0, fs: 16, laneH: 30, speed: 100, pad: 8 };
    const geom = () => {
      const scr = screenRef.current, layer = dmRef.current;
      if (!scr || !layer) return;
      const o = dmPrefs.current;
      const r = scr.getBoundingClientRect(), immersive = live.current.imm;
      // 竖屏常规态：弹幕在银幕外 28px 开始淡入、淡出；横屏两侧没有留白，贴着银幕边
      const BLEED = dpRef.current?.classList.contains('landscape') ? 0 : 28;
      const left = immersive ? 0 : Math.max(0, r.left - BLEED);
      const right = immersive ? innerWidth : Math.min(innerWidth, r.right + BLEED);
      const width = right - left;
      const height = Math.max(60, r.height * (o.area === 'top' ? 0.4 : 0.74));
      const fs = Math.round(clamp(r.height * 0.0225, 13, 24) * [0.86, 1, 1.2][o.size]);
      const key = [left, r.top, width, height, fs, immersive, r.left, r.right, BLEED].map((x) => Math.round(+x)).join();
      if (key === geomKey.current) return;
      geomKey.current = key;
      // 所有弹幕同一个速度：一条 12 个字的弹幕穿过跑道用 7～13 秒，跑道越宽越久
      Object.assign(G, { left, width, fs, laneH: fs * 1.9, speed: (width + 12 * fs) / clamp(width / 95, 7, 13) });
      Object.assign(layer.style, { left: `${left}px`, top: `${r.top}px`, width: `${width}px`, height: `${height}px` });
      layer.style.setProperty('--dm-fs', `${fs}px`);
      const a = `rgba(0,0,0,${immersive ? 0.6 : 0.38})`, L = r.left - left, R = r.right - left;
      const mask = immersive
        ? `linear-gradient(90deg, ${a} 0, ${a} ${Math.max(0, L - 48)}px, #000 ${L}px, #000 ${R}px, ${a} ${R + 48}px, ${a} 100%)`
        : `linear-gradient(90deg, transparent 0, #000 ${L}px, #000 ${R}px, transparent 100%)`;
      layer.style.maskImage = mask;
      layer.style.webkitMaskImage = mask;
      // 分轨道：从上往下找第一条已经空出入口的轨道，都占着就丢掉这条（宁可少，不重叠）
      G.pad = Math.max(8, 52 - r.top);
      const lanes = Math.max(1, Math.floor((height - G.pad) / G.laneH));
      const free = new Array(lanes).fill(-1e9);
      for (const d of dmList.current) {
        const w = ([...d.text].length + (d.like >= HOT_LIKE || d.plus >= HOT_PLUS ? 4 : 0)) * fs;
        d.lane = free.findIndex((f) => f <= d.t);
        d.w0 = w;
        if (d.lane >= 0) free[d.lane] = d.t + (w + 56) / G.speed;
        d.el?.remove();
        d.el = null;
      }
    };
    const frame = () => {
      raf = requestAnimationFrame(frame);
      const layer = dmRef.current, v = videoRef.current;
      if (!layer || !v) return;
      const o = dmPrefs.current;
      layer.classList.toggle('off', !o.on);
      layer.style.setProperty('--dm-o', String(o.op));
      if (!o.on) return;
      geom();
      const t = v.currentTime;
      for (const d of dmList.current) {
        const alive = d.lane >= 0 && t >= d.t && t < d.t + (G.width + (d.el ? d.w : d.w0)) / G.speed;
        if (!alive) {
          if (d.el) { d.el.remove(); d.el = null; }
          continue;
        }
        if (!d.el) {
          const el = (d.el = document.createElement('div'));
          const hot = d.like >= HOT_LIKE || d.plus >= HOT_PLUS;
          el.className = 'dp-dmi' + (d.top ? ' top' : hot ? ' hot' : '');
          el.textContent = d.text;
          if (hot) {
            const s = document.createElement('small');
            const k = (n: number) => (n >= 1000 ? (n / 1000).toFixed(1).replace('.0', '') + 'k' : String(n));
            s.textContent = d.plus * 10 > d.like ? `+1 ×${k(d.plus)}` : `赞 ${k(d.like)}`;
            el.appendChild(s);
          }
          layer.appendChild(el);
          d.w = el.offsetWidth;
        }
        const x = G.width - (t - d.t) * G.speed;
        d.el.style.transform = `translate(${x.toFixed(1)}px, ${(G.pad + d.lane * G.laneH).toFixed(1)}px)`;
      }
    };
    raf = requestAnimationFrame(frame);
    return () => cancelAnimationFrame(raf);
  }, []);
  // 字号、区域变了重新分轨道
  useEffect(() => {
    geomKey.current = '';
  }, [prefs.dm.size, prefs.dm.area, imm]);

  /* ── 氛围光：每 120ms 把画面画进 32px 画布，CSS 负责放大模糊；每秒按亮度和色彩浓度补偿 ── */
  useEffect(() => {
    const amb = ambRef.current, v = videoRef.current, dp = dpRef.current;
    if (!amb || !v || !dp) return;
    const ctx = amb.getContext('2d', { willReadFrequently: true });
    if (!ctx) return;
    let canSample = cors;
    const paint = () => {
      try {
        if (v.readyState >= 2) ctx.drawImage(v, 0, 0, amb.width, amb.height);
      } catch {
        /* 还没有画面 */
      }
    };
    const sample = () => {
      if (!canSample || v.readyState < 2) return;
      try {
        const d = ctx.getImageData(0, 0, amb.width, amb.height).data;
        let l = 0, c = 0;
        const n = d.length / 4;
        for (let i = 0; i < d.length; i += 4) {
          const r = d[i], g = d[i + 1], b = d[i + 2];
          l += 0.2126 * r + 0.7152 * g + 0.0722 * b;
          c += Math.max(r, g, b) - Math.min(r, g, b);
        }
        l /= n * 255;
        c /= n * 255;
        dp.style.setProperty('--amb-b', clamp(0.42 / Math.max(l, 0.03), 0.9, 5).toFixed(2));
        dp.style.setProperty('--amb-s', clamp(1.3 + (0.24 - c) * 7, 1.3, 2.8).toFixed(2));
        dp.style.setProperty('--base-o', clamp(0.36 - l * 0.6, 0.06, 0.32).toFixed(2));
      } catch {
        // 画布被跨域污染读不到像素：停掉补偿，用 CSS 里的固定参数
        canSample = false;
        ['--amb-b', '--amb-s', '--base-o'].forEach((k) => dp.style.removeProperty(k));
      }
    };
    const p = window.setInterval(() => !v.paused && paint(), 120);
    const s = window.setInterval(sample, 1000);
    const now = () => { paint(); sample(); };
    v.addEventListener('seeked', now);
    v.addEventListener('loadeddata', now);
    return () => {
      clearInterval(p);
      clearInterval(s);
      v.removeEventListener('seeked', now);
      v.removeEventListener('loadeddata', now);
    };
  }, [cors]);

  /* ── 档位：按银幕两侧剩余宽度定 ── */
  useEffect(() => {
    const f = () => {
      const sw = (Math.min(innerHeight - 88, 1100) * 9) / 16, side = innerWidth - 64 - sw;
      const narrow = !land && side < 300;
      setTier(narrow ? 'narrow' : !land && side / 2 < 290 ? 'compact' : '');
    };
    f();
    addEventListener('resize', f);
    return () => removeEventListener('resize', f);
  }, [land]);

  /* 竖排剧名排出来以后量一次：高度不够会被挤出第三列，这时退回横排（直接改 class，不进 React 状态） */
  const fitTitle = () => {
    const el = infoRef.current, tv = tvRef.current;
    if (!el) return;
    el.classList.toggle('title-h', !cols);
    if (!cols || land || !tv || !tv.offsetWidth) return;
    const fs = parseFloat(getComputedStyle(tv).fontSize);
    if (tv.offsetWidth > fs * 1.5 * cols.length + 6) el.classList.add('title-h');
  };
  useLayoutEffect(fitTitle);
  useEffect(() => {
    addEventListener('resize', fitTitle);
    return () => removeEventListener('resize', fitTitle);
  });

  /* 选集格高：把右栏可用高度平分给各行，38～64px */
  useEffect(() => {
    const sc = scrollRef.current, grid = gridRef.current;
    if (!sc || !grid) return;
    const fit = () => {
      const cs = getComputedStyle(grid);
      const n = cs.gridTemplateColumns.split(' ').length, rows = Math.ceil(episodes.length / n);
      const gap = parseFloat(cs.rowGap) || 7;
      if (!sc.clientHeight || !rows) return;
      grid.style.setProperty('--ep-h', `${clamp(Math.floor((sc.clientHeight - 4 - (rows - 1) * gap) / rows), 38, 64)}px`);
    };
    const ro = new ResizeObserver(() => requestAnimationFrame(fit));
    ro.observe(sc);
    fit();
    return () => ro.disconnect();
  }, [episodes.length, tier, land, imm]);

  // 当前集滚进视野。不用 scrollIntoView：抽屉收在屏幕外时它会把整个页面横向带走
  useEffect(() => {
    const sc = scrollRef.current, el = gridRef.current?.children[cur] as HTMLElement | undefined;
    if (sc && el && (el.offsetTop < sc.scrollTop || el.offsetTop + el.offsetHeight > sc.scrollTop + sc.clientHeight)) {
      sc.scrollTop = el.offsetTop - sc.clientHeight / 2;
    }
  }, [cur, series, tier]);

  /* ── 网页全屏 / 全屏；系统全屏和窗口状态双向同步 ── */
  const setFullMode = (next: '' | 'page' | 'screen') => {
    setFull(next);
    setDrawer(false);
    wake();
    const want = next === 'screen';
    api.isFullScreen().then((fs) => { if (fs !== want) return api.toggleFullScreen(); }).catch(() => {});
  };
  const togglePage = () => setFullMode(full === 'page' ? '' : 'page');
  const toggleScreen = () => setFullMode(full === 'screen' ? '' : 'screen');
  useEffect(() => {
    // 用户点绿灯进出系统全屏，也跟着进出全屏态
    const stop = api.onFullScreenChange((fs) => {
      if (fs) setFull('screen');
      else if (live.current.full === 'screen') setFull('');
      setDrawer(false);
    });
    return () => {
      stop();
      if (live.current.full === 'screen') api.isFullScreen().then((fs) => { if (fs) return api.toggleFullScreen(); }).catch(() => {});
    };
  }, []);

  /* ── 空闲隐藏 ── */
  const wake = () => {
    setIdle(false);
    clearTimeout(idleTimer.current);
    idleTimer.current = window.setTimeout(() => {
      const s = live.current;
      if (!s.paused && !s.menu && !s.drawer) setIdle(true);
    }, 2600);
  };
  useEffect(() => () => clearTimeout(idleTimer.current), []);

  /* ── 播放控制 ── */
  const toggle = () => {
    const v = videoRef.current;
    if (!v) return;
    if (v.paused) v.play().catch(() => {});
    else v.pause();
  };

  const markSeen = (i: number) => {
    const id = series?.episodes[i]?.videoId;
    if (id && !seen.has(id)) setSeen((s) => new Set(s).add(id));
  };

  const gotoEp = (n: number) => {
    if (!series) return;
    if (n < 0 || n >= series.episodes.length) {
      flash(n < 0 ? '已经是第一集' : '已经是最后一集');
      return;
    }
    if (n === cur || switching.current) return;
    switching.current = true;
    const v = videoRef.current;
    if (v && v.duration && v.currentTime > v.duration * 0.9) markSeen(cur);
    const up = n > cur;
    setAnim(up ? 'out-up' : 'out-down');
    setCancelNext(false);
    window.setTimeout(() => {
      startAt.current = 0;
      wantPlay.current = true;
      setCur(n);
      setTime({ t: 0, d: 0, buf: 0 });
      setAnim(up ? 'in-up' : 'in-down');
      setCard((k) => k + 1);
      window.setTimeout(() => {
        setAnim('');
        switching.current = false;
      }, 360);
    }, 200);
  };

  const stepRate = (d: number) => {
    const r = RATES[clamp(RATES.indexOf(rate) + d, 0, RATES.length - 1)];
    applyRate(r);
  };
  const applyRate = (r: number) => {
    setRate(r);
    if (videoRef.current) videoRef.current.playbackRate = r;
    flash(`${r}× 倍速`);
  };
  const toggleMute = () => {
    const v = videoRef.current;
    if (!v) return;
    v.muted = !v.muted;
    setMuted(v.muted);
    flash(v.muted ? '已静音' : '已恢复声音');
  };
  const toggleDm = () => {
    setDm({ on: !prefs.dm.on });
    flash(prefs.dm.on ? '弹幕已关' : '弹幕已开');
  };
  const pickQuality = (def: string) => {
    const v = videoRef.current;
    if (v && stream && def !== stream.definition) {
      startAt.current = v.currentTime;
      wantPlay.current = !v.paused;
    }
    setPrefs({ quality: def });
    setMenu('');
    flash(`已切换到 ${def.toUpperCase()}`);
  };

  const back = () => {
    if (imm) return setFullMode('');
    if (((window.history.state as { idx?: number } | null)?.idx ?? 0) > 0) nav(-1);
    else nav('/drama');
  };

  /* ── 键盘 ── */
  const onKey = (e: KeyboardEvent) => {
    if (e.metaKey || e.ctrlKey || e.altKey) return;
    if ((e.target as HTMLElement | null)?.closest?.('input, textarea')) return;
    wake();
    if (keys) {
      setKeys(false);
      if (e.key === 'Escape' || e.key === '?') return;
    }
    const v = videoRef.current;
    switch (e.key) {
      case ' ':
        e.preventDefault();
        (document.activeElement as HTMLElement | null)?.blur?.();
        toggle();
        break;
      case 'ArrowLeft':
        if (v) v.currentTime = Math.max(0, v.currentTime - 5);
        flash('− 5 秒');
        break;
      case 'ArrowRight':
        if (v && v.duration) v.currentTime = Math.min(v.duration - 0.2, v.currentTime + 5);
        flash('+ 5 秒');
        break;
      case 'ArrowUp':
        e.preventDefault();
        gotoEp(cur - 1);
        break;
      case 'ArrowDown':
        e.preventDefault();
        gotoEp(cur + 1);
        break;
      case 'f': case 'F': toggleScreen(); break;
      case 'w': case 'W': togglePage(); break;
      case 'e': case 'E': setDrawer((d) => !d); break;
      case 'm': case 'M': toggleMute(); break;
      case 'd': case 'D': toggleDm(); break;
      case '[': stepRate(-1); break;
      case ']': stepRate(1); break;
      case '?': setKeys(true); break;
      case 'Escape':
        if (menu) setMenu('');
        else if (drawer) setDrawer(false);
        else back();
        break;
    }
  };
  const keyRef = useRef(onKey);
  keyRef.current = onKey;
  useEffect(() => {
    const h = (e: KeyboardEvent) => keyRef.current(e);
    addEventListener('keydown', h);
    return () => removeEventListener('keydown', h);
  }, []);

  /* ── 视频事件 ── */
  const onMeta = () => {
    const v = videoRef.current;
    if (!v) return;
    if (startAt.current > 0 && startAt.current < v.duration - 1) v.currentTime = startAt.current;
    startAt.current = 0;
    v.playbackRate = rate;
    setReady(true);
    // WebView 不让没有点击的有声自动播放：先静音播，提示怎么开声音
    if (wantPlay.current)
      v.play().catch((e: Error) => {
        if (e.name !== 'NotAllowedError' || v.muted) return setPaused(true);
        v.muted = true;
        setMuted(true);
        v.play().then(() => flash('已静音播放，按 M 开声音'), () => setPaused(true));
      });
  };
  const onTime = () => {
    const v = videoRef.current;
    if (!v) return;
    const buf = v.buffered.length ? v.buffered.end(v.buffered.length - 1) : 0;
    setTime({ t: v.currentTime, d: v.duration || 0, buf });
    if (Date.now() - lastSave.current > 5000) persist();
  };
  const onEnded = () => {
    markSeen(cur);
    if (prefs.auto && !cancelNext && cur < episodes.length - 1) gotoEp(cur + 1);
  };
  const onError = () => {
    const v = videoRef.current;
    if (!v || !stream) return;
    // 带 crossorigin 放不了就去掉再试，代价是氛围光不做亮度补偿
    if (cors) {
      startAt.current = v.currentTime;
      setCors(false);
      return;
    }
    setPlayErr('这一集播放失败');
  };

  const seekRef = useRef<HTMLDivElement>(null);
  const seekAt = (e: React.PointerEvent) => {
    const v = videoRef.current, r = seekRef.current?.getBoundingClientRect();
    if (!v || !r || !v.duration) return;
    v.currentTime = clamp((e.clientX - r.left) / r.width, 0, 1) * v.duration;
    onTime();
  };

  /* ── 派生显示 ── */
  const pct = time.d ? (time.t / time.d) * 100 : 0;
  const left = time.d - time.t;
  const showNext = prefs.auto && !cancelNext && time.d > 0 && left <= 5 && left > 0 && cur < episodes.length - 1 && !paused;
  const epNo = (i: number) => episodes[i]?.index || i + 1;
  const kind = summary?.kind || series?.categories[0] || summary?.categories[0] || '';
  const tags = (series?.categories.length ? series.categories : summary?.categories || []).slice(0, 4);
  const [playN, playU] = bigNum(series?.playCount || 0);
  const restEps = episodes.length - 1 - cur;
  const intro = series?.intro || summary?.intro || '';
  const score = summary?.score && summary.score !== '0' ? summary.score : '';
  const finished = series?.finished ?? true;
  const compactLine = [kind, score && `评分 ${score}`, summary?.heat || (series?.playCount ? `${playN}${playU}播放` : '')].filter(Boolean).join(' · ');

  const rootCls = ['dp', imm && 'immersive', drawer && 'drawer', idle && 'idle', land && 'landscape', tier, paused && 'paused']
    .filter(Boolean)
    .join(' ');

  if (loadErr) {
    return (
      <main className="dp">
        <div className="dp-drag" data-tauri-drag-region />
        <button className="dp-back" onClick={back}>
          <svg viewBox="0 0 24 24"><path d="M15 6l-6 6 6 6" /></svg>
          <span>短剧</span>
        </button>
        <div className="empty-state" style={{ gridColumn: '1 / -1' }}>
          <p>{loadErr}</p>
        </div>
      </main>
    );
  }

  return (
    <main
      ref={dpRef}
      className={rootCls}
      onMouseMove={wake}
      onClick={(e) => !(e.target as Element).closest('.dp-menu') && setMenu('')}
    >
      <canvas className="dp-ambient" ref={ambRef} width={32} height={32} />
      <div className="dp-glow" />
      <div className="dp-veil" />
      <div className="dp-dm" ref={dmRef} aria-hidden="true" />
      <div className="dp-drag" data-tauri-drag-region />

      <button className="dp-back" title="返回 (Esc)" onClick={back}>
        <svg viewBox="0 0 24 24"><path d="M15 6l-6 6 6 6" /></svg>
        <span className="nm-title">短剧</span>
        <span className="im-title">{title} · 第 {epNo(cur)} 集</span>
      </button>

      {/* 左：剧情 */}
      <aside className="dp-info" ref={infoRef}>
        <div className="dp-spine">
          <h1 className="dp-title">
            <span className="dp-tv" ref={tvRef}>
              {cols?.map((c, i) => (
                <span key={i}>
                  {c.map((k, j) => (/^[A-Za-z0-9]+$/.test(k) ? <i key={j} className={k.length <= 2 ? 'tcy' : 'hblk'}>{k}</i> : k))}
                </span>
              ))}
            </span>
            <span className="dp-th">{title}</span>
          </h1>
          {total > 0 && (
            <div className="dp-meta">
              {finished ? `全${toCn(total)}集` : `更新至${toCn(total)}集`}
              {kind && <> · <i>{kind}</i></>}
            </div>
          )}
        </div>
        <div className="dp-facts">
          <div className="dp-now"><span>第 {epNo(cur)} 集</span></div>
          <div className="dp-stats">
            {score && <div className="dp-stat"><b>{score}</b><span>评分</span></div>}
            {!!series?.playCount && <div className="dp-stat"><b>{playN}<small>{playU}</small></b><span>播放</span></div>}
            <div className="dp-stat"><b>{total}<small>集</small></b><span>{finished ? '已完结' : '连载中'}</span></div>
          </div>
          {tags.length > 0 && <div className="dp-tags">{tags.map((t) => <span className="dp-tag" key={t}>{t}</span>)}</div>}
          {intro && (
            <>
              <p className={`dp-desc${descOpen ? ' open' : ''}`}>{intro}</p>
              {intro.length > 70 && <button className="dp-more" onClick={() => setDescOpen((o) => !o)}>{descOpen ? '收起' : '展开'}</button>}
            </>
          )}
          {summary?.copyright && (
            <div className="dp-actions">
              <span className="dp-copy">{summary.copyright}</span>
            </div>
          )}
        </div>
        {/* 只在横屏内容下出现：银幕下面那行右侧的下一集 */}
        <div className="dp-binge">
          {restEps > 0 && (
            <button className="dp-binge-next" onClick={() => gotoEp(cur + 1)}>
              <span><small>下一集</small><b>第 {epNo(cur + 1)} 集</b></span>
              <em><svg viewBox="0 0 24 24">{Icon.play}</svg>播放</em>
            </button>
          )}
        </div>
      </aside>

      {/* 中：银幕 */}
      <section ref={screenRef} className={`dp-screen${paused ? ' paused' : ''}${ready ? ' ready' : ''}${menu ? ' menu-open' : ''}`}>
        <div
          className={`dp-inner${anim ? ` ${anim}` : ''}`}
          onClick={() => {
            clearTimeout(clickTimer.current);
            clickTimer.current = window.setTimeout(toggle, 220);
          }}
          onDoubleClick={() => {
            clearTimeout(clickTimer.current);
            toggleScreen();
          }}
        >
          <video
            ref={videoRef}
            key={cors ? 'cors' : 'plain'}
            src={stream?.src}
            crossOrigin={cors ? 'anonymous' : undefined}
            playsInline
            preload="auto"
            style={{ objectFit: 'contain' }}
            onLoadedMetadata={onMeta}
            onPlay={() => { setPaused(false); wake(); }}
            onPause={() => setPaused(true)}
            onTimeUpdate={onTime}
            onProgress={onTime}
            onEnded={onEnded}
            onError={onError}
          />
        </div>
        {(playErr || !series || !stream) && (
          <div className="dp-msg">
            {playErr ? (
              <>
                <span>{playErr}</span>
                <button onClick={() => setRetry((n) => n + 1)}>重试</button>
              </>
            ) : (
              <span>加载中…</span>
            )}
          </div>
        )}
        {card > 0 && (
          <div className="dp-epcard" key={card}>
            <div><b>第 {epNo(cur)} 集</b><span>EPISODE {epNo(cur)}</span></div>
          </div>
        )}
        <div className="dp-bigplay"><svg viewBox="0 0 24 24">{Icon.play}</svg></div>
        <div className={`dp-osd${osd.show ? ' show' : ''}`}>{osd.text}</div>

        {showNext && (
          <div className="dp-nextup" onClick={() => gotoEp(cur + 1)}>
            <div className="ring">
              <svg viewBox="0 0 32 32">
                <circle className="bg" cx="16" cy="16" r="13" />
                <circle className="fg" cx="16" cy="16" r="13" style={{ strokeDashoffset: 81.7 * (1 - left / 5) }} />
              </svg>
              <i>{Math.ceil(left)}</i>
            </div>
            <div><div className="nu-t">即将播放</div><div className="nu-n">第 {epNo(cur + 1)} 集</div></div>
            <button className="nu-x" onClick={(e) => { e.stopPropagation(); setCancelNext(true); }}>取消</button>
          </div>
        )}

        {menu && (
          <div className={`dp-menu${menu === 'dm' ? ' dm-set' : ''}`}>
            {menu === 'rate' &&
              RATES.slice().reverse().map((r) => (
                <button key={r} className={r === rate ? 'on' : ''} onClick={() => { applyRate(r); setMenu(''); }}>
                  {r}×{r === 1 && <small>正常</small>}
                </button>
              ))}
            {menu === 'q' &&
              info?.streams.map((s) => (
                <button key={s.definition} className={s.definition === stream?.definition ? 'on' : ''} onClick={() => pickQuality(s.definition)}>
                  {s.definition.toUpperCase()}<small>{QUAL_NAME[s.definition.toLowerCase()] || ''}</small>
                </button>
              ))}
            {menu === 'dm' && (
              <>
                <div className="set-row">
                  <span>弹幕</span>
                  <button className={`dp-switch${prefs.dm.on ? ' on' : ''}`} onClick={() => setDm({ on: !prefs.dm.on })}><i /></button>
                </div>
                <div className="set-row">
                  <span>不透明度</span>
                  <input type="range" min={30} max={100} step={5} value={Math.round(prefs.dm.op * 100)} onChange={(e) => setDm({ op: +e.target.value / 100 })} />
                </div>
                <div className="set-row">
                  <span>字号</span>
                  <div className="seg">
                    {(['小', '标准', '大'] as const).map((n, i) => (
                      <button key={n} className={prefs.dm.size === i ? 'on' : ''} onClick={() => setDm({ size: i as 0 | 1 | 2 })}>{n}</button>
                    ))}
                  </div>
                </div>
                <div className="set-row">
                  <span>显示区域</span>
                  <div className="seg">
                    {([['top', '上半屏'], ['full', '全屏']] as const).map(([k, n]) => (
                      <button key={k} className={prefs.dm.area === k ? 'on' : ''} onClick={() => setDm({ area: k })}>{n}</button>
                    ))}
                  </div>
                </div>
                <div className="set-note">只显示红果精选的部分弹幕。按 D 快速开关</div>
              </>
            )}
          </div>
        )}

        <div className="dp-ctrl">
          <div
            className="dp-seek"
            ref={seekRef}
            onPointerDown={(e) => { e.currentTarget.setPointerCapture(e.pointerId); seekAt(e); }}
            onPointerMove={(e) => e.currentTarget.hasPointerCapture(e.pointerId) && seekAt(e)}
          >
            <div className="dp-seek-track">
              <div className="dp-seek-buf" style={{ width: `${time.d ? (time.buf / time.d) * 100 : 0}%` }} />
              <div className="dp-seek-fill" style={{ width: `${pct}%` }} />
            </div>
          </div>
          <div className="dp-row">
            <button className="dp-ic" title="播放/暂停 (空格)" onClick={toggle}>
              <svg className="solid" viewBox="0 0 24 24">{paused ? Icon.play : Icon.pause}</svg>
            </button>
            <button className="dp-ic dp-minor" title="下一集 (↓)" onClick={() => gotoEp(cur + 1)}>
              <svg className="solid" viewBox="0 0 24 24">{Icon.next}</svg>
            </button>
            <span className="dp-time">{fmtTime(time.t)} / {fmtTime(time.d)}</span>
            <span className="dp-sp" />
            <button className="dp-txt" title="倍速 ( [ / ] )" onClick={(e) => { e.stopPropagation(); setMenu(menu === 'rate' ? '' : 'rate'); }}>
              {rate === 1 ? '倍速' : `${rate}×`}
            </button>
            {stream && (
              <button className="dp-txt dp-minor" title="清晰度" onClick={(e) => { e.stopPropagation(); setMenu(menu === 'q' ? '' : 'q'); }}>
                {stream.definition.toUpperCase()}
              </button>
            )}
            <button className="dp-ic dp-minor" title="静音 (M)" onClick={toggleMute}>
              <svg viewBox="0 0 24 24">{muted ? Icon.mute : Icon.vol}</svg>
            </button>
            <button className={`dp-ic dp-dmbtn${prefs.dm.on ? '' : ' off'}`} title="弹幕 (D)" onClick={(e) => { e.stopPropagation(); setMenu(menu === 'dm' ? '' : 'dm'); }}>
              <b>弹</b>
            </button>
            <button className="dp-ic dp-blist" title="选集 (E)" onClick={(e) => { e.stopPropagation(); setDrawer((d) => !d); }}>
              <svg viewBox="0 0 24 24">{Icon.list}</svg>
            </button>
            <button className={`dp-ic dp-minor${full === 'page' ? ' on' : ''}`} title={full === 'page' ? '退出网页全屏 (W)' : '网页全屏 (W)'} onClick={togglePage}>
              <svg viewBox="0 0 24 24">{full === 'page' ? Icon.pageExit : Icon.page}</svg>
            </button>
            <button className="dp-ic" title={full === 'screen' ? '退出全屏 (F)' : '全屏 (F)'} onClick={toggleScreen}>
              <svg viewBox="0 0 24 24">{full === 'screen' ? Icon.fullExit : Icon.full}</svg>
            </button>
          </div>
        </div>
      </section>

      {/* 右：选集 */}
      <aside className="dp-eps">
        <div className="dp-epsc">
          <h2>{title}</h2>
          {compactLine && <p>{compactLine}</p>}
        </div>
        <div className="dp-eps-head">
          <h3>选集</h3>
          <span>看到 <b>{epNo(cur)}</b> / {total}</span>
        </div>
        <div className="dp-eps-scroll" ref={scrollRef}>
          <div className={`dp-grid${episodes.length <= 24 ? ' few' : ''}`} ref={gridRef}>
            {episodes.map((e, i) => (
              <button
                key={e.videoId}
                className={`dp-ep${i === cur ? ' cur' : seen.has(e.videoId) ? ' seen' : ''}`}
                title={`第 ${epNo(i)} 集`}
                onClick={() => gotoEp(i)}
              >
                <em>{epNo(i)}</em>
                <span className="dp-bars"><i /><i /><i /></span>
              </button>
            ))}
          </div>
        </div>
        <div className="dp-eps-foot">
          <button className={`dp-switch${prefs.auto ? ' on' : ''}`} onClick={() => setPrefs({ auto: !prefs.auto })}>
            <i />自动连播
          </button>
          <button className="dp-kbd-hint" onClick={() => setKeys(true)}><kbd>?</kbd>&nbsp; 快捷键</button>
        </div>
      </aside>

      <div className="dp-sidenav">
        <button title="上一集 (↑)" onClick={() => gotoEp(cur - 1)}><svg viewBox="0 0 24 24"><path d="M6 15l6-6 6 6" /></svg></button>
        <span><b>{epNo(cur)}</b>/{total}</span>
        <button title="下一集 (↓)" onClick={() => gotoEp(cur + 1)}><svg viewBox="0 0 24 24"><path d="M6 9l6 6 6-6" /></svg></button>
        <button title="选集 (E)" style={{ marginTop: 10 }} onClick={(e) => { e.stopPropagation(); setDrawer((d) => !d); }}>
          <svg viewBox="0 0 24 24">{Icon.list}</svg>
        </button>
      </div>

      <div
        className="dp-reel"
        onMouseMove={(e) => {
          const seg = (e.target as Element).closest('.dp-reel-seg') as HTMLElement | null;
          if (!seg) return;
          const r = seg.getBoundingClientRect();
          setTip({ n: Number(seg.dataset.n), x: clamp(r.left + r.width / 2, 60, innerWidth - 60) });
        }}
        onMouseLeave={() => setTip(null)}
      >
        {episodes.map((e, i) => (
          <div
            key={e.videoId}
            data-n={i}
            className={`dp-reel-seg${i === cur ? ' cur' : seen.has(e.videoId) ? ' seen' : ''}`}
            style={i === cur ? ({ '--p': `${pct}%` } as React.CSSProperties) : undefined}
            onClick={() => gotoEp(i)}
          >
            <i />
          </div>
        ))}
      </div>
      {tip && (
        <div className="dp-reel-tip" style={{ left: tip.x }}>
          第 {epNo(tip.n)} 集{tip.n === cur ? ' · 正在播放' : seen.has(episodes[tip.n]?.videoId) ? ' · 已看' : ''}
        </div>
      )}

      {keys && (
        <div className="dp-keys" onClick={() => setKeys(false)}>
          <div className="dp-keys-box">
            <h4>快捷键</h4>
            <dl>
              <dt>播放 / 暂停</dt><dd><kbd>空格</kbd></dd>
              <dt>快退 / 快进 5 秒</dt><dd><kbd>←</kbd><kbd>→</kbd></dd>
              <dt>上一集 / 下一集</dt><dd><kbd>↑</kbd><kbd>↓</kbd></dd>
              <dt>网页全屏</dt><dd><kbd>W</kbd></dd>
              <dt>全屏</dt><dd><kbd>F</kbd></dd>
              <dt>选集面板（全屏 / 窄窗口）</dt><dd><kbd>E</kbd></dd>
              <dt>减速 / 加速</dt><dd><kbd>[</kbd><kbd>]</kbd></dd>
              <dt>弹幕开关</dt><dd><kbd>D</kbd></dd>
              <dt>静音</dt><dd><kbd>M</kbd></dd>
              <dt>退出全屏 / 返回</dt><dd><kbd>Esc</kbd></dd>
            </dl>
          </div>
        </div>
      )}
    </main>
  );
}

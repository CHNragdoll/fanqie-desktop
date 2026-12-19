// 短剧页的纯函数和本地记录

export const clamp = (x: number, a: number, b: number) => Math.min(b, Math.max(a, x));

export const fmtTime = (t: number) => {
  t = Math.max(0, t | 0);
  return `${(t / 60) | 0}:${String(t % 60).padStart(2, '0')}`;
};

export function toCn(n: number) {
  const d = '零一二三四五六七八九';
  if (n < 10) return d[n];
  if (n < 20) return '十' + (n % 10 ? d[n % 10] : '');
  if (n < 100) return d[(n / 10) | 0] + '十' + (n % 10 ? d[n % 10] : '');
  return String(n);
}

/** 播放量这类大数：1.2亿、5289万 */
export function bigNum(n: number): [string, string] {
  if (n >= 1e8) return [(n / 1e8).toFixed(1).replace(/\.0$/, ''), '亿'];
  if (n >= 1e4) return [String(Math.round(n / 1e4)), '万'];
  return [String(n), ''];
}

/* ── 竖排剧名 ── */
const TITLE_MAX = 16, COL_MAX = 10, ONE_COL_MAX = 9; // 总字数上限、单列上限、不拆列的上限
const toks = (seg: string): string[] => [...(seg.match(/[A-Za-z0-9]+|[\s\S]/gu) || [])];

/** 返回两列以内的竖排方案（每列是字和数字块的序列）；排不了返回 null，改用横排 */
export function layoutTitle(raw: string): string[][] | null {
  const t = raw.replace(/[《》]/g, '');
  let cols = t
    .replace(/([！!？?])/g, '$1\u0000')
    .split(/[，,、：:；;·—\s\u0000]+/)
    .filter(Boolean)
    .map(toks);
  const all = cols.flat();
  if (all.some((k) => /^[A-Za-z0-9]{5,}$/.test(k))) return null;
  if (all.filter((k) => !/[！!？?]/.test(k)).length > TITLE_MAX) return null;
  if (cols.length === 1 && cols[0].length > ONE_COL_MAX) {
    // 没标点的长剧名：取中点之前最后一个词边界拆成两列，上列短、下列长
    const text = cols[0].join(''), mid = text.length / 2;
    let cut = -1;
    try {
      // 项目的 TS lib 里还没有 Intl.Segmenter 的类型
      const Seg = (Intl as unknown as { Segmenter: new (l: string, o: object) => { segment(t: string): Iterable<{ index: number }> } }).Segmenter;
      for (const s of new Seg('zh', { granularity: 'word' }).segment(text)) if (s.index >= 3 && s.index < mid) cut = s.index;
    } catch {
      /* 没有分词器就从中间切 */
    }
    if (cut <= 0) cut = Math.floor(mid);
    cols = [toks(text.slice(0, cut)), toks(text.slice(cut))];
  }
  if (cols.length > 2) {
    // 三段以上：并成最均衡的两列，段间空一格
    let bi = 1, bd = 1e9;
    for (let i = 1; i < cols.length; i++) {
      const d = Math.abs(cols.slice(0, i).flat().length - cols.slice(i).flat().length);
      if (d < bd) { bd = d; bi = i; }
    }
    const join = (arr: string[][]) => arr.reduce<string[]>((o, c, i) => o.concat(i ? ['\u3000'] : [], c), []);
    cols = [join(cols.slice(0, bi)), join(cols.slice(bi))];
  }
  return cols.some((c) => c.length > COL_MAX) ? null : cols;
}

/* ── 弹幕文本 ── */
// 认识的表情代码换成系统 emoji，不认识的整段去掉；同一个表情连刷最多留 3 个
const EMOJI: Record<string, string> = {
  送花: '🌹', 笑哭: '😂', 大哭: '😭', 赞: '👍', 爱心: '❤️', 鼓掌: '👏', 捂脸: '🤦', 惊讶: '😮',
  生气: '😠', 奸笑: '😏', 玫瑰: '🌹', 比心: '🫶', 偷笑: '🤭', 流泪: '😢', 发怒: '😡',
};
export const dmText = (raw: string) =>
  raw
    .replace(/\[([^[\]]{1,6})\]/g, (_, k: string) => EMOJI[k] || '')
    .replace(/(\p{Extended_Pictographic}\uFE0F?)\1{3,}/gu, '$1$1$1')
    .trim();

/* ── 看到哪了 ── */
export interface DramaProgress {
  id: string;
  title: string;
  cover: string;
  total: number;
  /** 正在看的分集 id 与位置（秒） */
  videoId: string;
  ep: number;
  t: number;
  /** 看完的分集 id */
  seen: string[];
  at: number;
}

const PROGRESS_KEY = 'fanqie.drama.progress.v1';

export function readProgress(): DramaProgress[] {
  try {
    const list = JSON.parse(localStorage.getItem(PROGRESS_KEY) || '[]');
    return Array.isArray(list) ? list : [];
  } catch {
    return [];
  }
}

export function saveProgress(p: DramaProgress) {
  const list = [p, ...readProgress().filter((x) => x.id !== p.id)].slice(0, 30);
  try {
    localStorage.setItem(PROGRESS_KEY, JSON.stringify(list));
  } catch {
    /* 存不下就算了 */
  }
}

/* ── 播放偏好 ── */
export interface DramaPrefs {
  quality: string;
  auto: boolean;
  dm: { on: boolean; op: number; size: 0 | 1 | 2; area: 'top' | 'full' };
}

const PREFS_KEY = 'fanqie.drama.prefs.v1';
const DEFAULT_PREFS: DramaPrefs = { quality: '720p', auto: true, dm: { on: true, op: 0.9, size: 1, area: 'top' } };

export function readPrefs(): DramaPrefs {
  try {
    const p = JSON.parse(localStorage.getItem(PREFS_KEY) || '{}');
    return { ...DEFAULT_PREFS, ...p, dm: { ...DEFAULT_PREFS.dm, ...p.dm } };
  } catch {
    return DEFAULT_PREFS;
  }
}

export function savePrefs(p: DramaPrefs) {
  try {
    localStorage.setItem(PREFS_KEY, JSON.stringify(p));
  } catch {
    /* 忽略 */
  }
}

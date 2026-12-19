// 短剧页的纯函数和本地记录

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

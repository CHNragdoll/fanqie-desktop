import type { ParaComment } from '@/types';

export interface NovelCommentBadges {
  author: boolean;
  vip: 'vip' | 'svip' | null;
  title: string | null;
}

const normalizeTitle = (value: string) =>
  value.normalize('NFKC').replace(/\s+/g, '').toLowerCase();

const normalizeName = (value: string | undefined) =>
  String(value || '').normalize('NFKC').trim().replace(/\s+/g, ' ').toLowerCase();

/** 作家/作者身份称号，和作者徽标重复，不再当称号显示 */
const AUTHOR_TITLE = /^(?:作者|作家)(?:lv\.?[0-9a-z]+)?$/i;
const VIP_TITLE = /^(svip|vip)(?:会员)?(?:lv\.?[0-9a-z]+)?$/i;

export function novelCommentBadges(
  comment: Pick<ParaComment, 'isAuthor' | 'isBookAuthor' | 'userName' | 'isVip' | 'titles'>,
  bookAuthor = '',
): NovelCommentBadges {
  let vip: 'vip' | 'svip' | null = comment.isVip ? 'vip' : null;
  let title: string | null = null;
  for (const raw of comment.titles || []) {
    const text = String(raw ?? '').trim();
    if (!text) continue;
    const normalized = normalizeTitle(text);
    if (AUTHOR_TITLE.test(normalized)) continue;
    const vipMatch = normalized.match(VIP_TITLE);
    if (vipMatch) {
      if (vipMatch[1] === 'svip') vip = 'svip';
      else if (vip !== 'svip') vip = 'vip';
      continue;
    }
    if (title === null) title = text;
  }

  // 后端按 creator_id 判定了就以它为准；拿不到 creator_id 时，is_author 且名字和本书作者一致才算
  const author = comment.isBookAuthor ?? (
    comment.isAuthor && !!bookAuthor && normalizeName(comment.userName) === normalizeName(bookAuthor)
  );
  return { author, vip, title };
}

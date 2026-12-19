import type { ReaderFontId, ReaderSettings, ReaderThemeId, ReadingMode } from '@/types';

export const FONT_SIZE = { min: 14, max: 28 };

export const READING_MODES: { value: ReadingMode; label: string }[] = [
  { value: 'scroll', label: '滚动' },
  { value: 'page', label: '翻页' },
];

export const LINE_HEIGHTS = [
  { value: 1.6, label: '紧凑' },
  { value: 1.8, label: '标准' },
  { value: 2.1, label: '宽松' },
];

export const PARA_SPACINGS = [
  { value: 0.3, label: '紧凑' },
  { value: 0.6, label: '标准' },
  { value: 1, label: '宽松' },
];

export const INDENTS = [
  { value: 'on', label: '空两字' },
  { value: 'off', label: '顶格' },
];

export const PAGE_WIDTHS = [
  { value: 600, label: '窄' },
  { value: 720, label: '中' },
  { value: 900, label: '宽' },
  /** 0 表示铺满窗口：全屏时也不在两边留大片空白 */
  { value: 0, label: '满屏' },
];

/** 漫画单独的宽度：条漫按正文宽度铺开时一格比一屏还高，默认缩到一格一屏 */
export const COMIC_WIDTHS = [
  { value: 0, label: '适应屏高' },
  { value: 480, label: '窄' },
  { value: 600, label: '中' },
  { value: 720, label: '宽' },
];

export const FONTS: { value: ReaderFontId; label: string; css: string }[] = [
  { value: 'serif', label: '宋体', css: 'var(--font-serif)' },
  { value: 'sans', label: '黑体', css: 'var(--font-sans)' },
  { value: 'kai', label: '楷体', css: "Georgia, 'Kaiti SC', 'STKaiti', 'KaiTi', serif" },
];

/** 导入的字体在设置里记作 custom:<id> */
export const CUSTOM_FONT_PREFIX = 'custom:';

export const customFontId = (font: ReaderFontId) => (font.startsWith(CUSTOM_FONT_PREFIX) ? font.slice(CUSTOM_FONT_PREFIX.length) : '');

/** 导入字体注册到 document.fonts 时用的名字 */
export const customFontFace = (id: string) => `fq-font-${id}`;

/** 正文的 font-family。导入的字体还没加载好（或文件已删）时先用宋体，加载好后再换上，排版只变一次 */
export function fontStackOf(font: ReaderFontId, ready: Record<string, true>): string {
  const id = customFontId(font);
  if (id) return ready[id] ? `"${customFontFace(id)}", ${FONTS[0].css}` : FONTS[0].css;
  return FONTS.find((f) => f.value === font)?.css || FONTS[0].css;
}

/** swatch 只用于面板里的色块，正文颜色在 index.css 按 data-reader-theme 定义 */
export const THEMES: { value: ReaderThemeId; label: string; swatch: string }[] = [
  { value: 'auto', label: '跟随应用', swatch: 'linear-gradient(135deg, #FAF9F5 50%, #262624 50%)' },
  { value: 'ivory', label: '象牙', swatch: '#FAF9F5' },
  { value: 'paper', label: '纸张', swatch: '#F0EEE6' },
  { value: 'sepia', label: '羊皮纸', swatch: '#F4ECD8' },
  { value: 'green', label: '护眼绿', swatch: '#CCE8CF' },
  { value: 'mist', label: '雾蓝', swatch: '#DCE4EC' },
  { value: 'night', label: '夜间', swatch: '#262624' },
  { value: 'ink', label: '墨黑', swatch: '#000000' },
];

export const DEFAULT_SETTINGS: ReaderSettings = {
  fontSize: 18,
  lineHeight: 1.8,
  pageWidth: 720,
  comicWidth: 0,
  theme: 'auto',
  fontFamily: 'serif',
  readingMode: 'scroll',
  paraSpacing: 0.6,
  indent: true,
};

const pick = <T,>(list: { value: T }[], v: unknown, fallback: T): T =>
  list.some((o) => o.value === v) ? (v as T) : fallback;

/** 兼容旧版设置：旧 theme 是颜色对象、fontFamily 是 CSS 字体名，统一回落到默认值 */
export function normalizeSettings(raw: Partial<Record<keyof ReaderSettings, unknown>> | null | undefined): ReaderSettings {
  const d = DEFAULT_SETTINGS;
  const size = Number(raw?.fontSize);
  return {
    fontSize: Number.isFinite(size) ? Math.min(FONT_SIZE.max, Math.max(FONT_SIZE.min, Math.round(size))) : d.fontSize,
    lineHeight: pick(LINE_HEIGHTS, raw?.lineHeight, d.lineHeight),
    pageWidth: pick(PAGE_WIDTHS, raw?.pageWidth, d.pageWidth),
    comicWidth: pick(COMIC_WIDTHS, raw?.comicWidth, d.comicWidth),
    theme: pick(THEMES, raw?.theme, d.theme),
    fontFamily: typeof raw?.fontFamily === 'string' && raw.fontFamily.startsWith(CUSTOM_FONT_PREFIX)
      ? (raw.fontFamily as ReaderFontId)
      : pick(FONTS, raw?.fontFamily, d.fontFamily),
    readingMode: pick(READING_MODES, raw?.readingMode, d.readingMode),
    paraSpacing: pick(PARA_SPACINGS, raw?.paraSpacing, d.paraSpacing),
    indent: typeof raw?.indent === 'boolean' ? raw.indent : d.indent,
  };
}

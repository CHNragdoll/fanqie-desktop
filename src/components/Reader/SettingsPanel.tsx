import { useEffect } from 'react';
import { message } from 'antd';
import { CloseOutlined, MinusOutlined, PlusOutlined } from '@ant-design/icons';
import { useReader } from '@/stores/reader';
import { useFonts } from '@/stores/fonts';
import type { ReaderFontId } from '@/types';
import { COMIC_DIRS, COMIC_MODES, COMIC_WIDTHS, CUSTOM_FONT_PREFIX, FONT_SIZE, FONTS, INDENTS, LINE_HEIGHTS, PARA_SPACINGS, PAGE_WIDTHS, READING_MODES, THEMES } from './options';

function Seg<T extends string | number>({ options, value, onChange }: {
  options: { value: T; label: string }[];
  value: T;
  onChange: (v: T) => void;
}) {
  return (
    <div className="rs-seg">
      {options.map((o) => (
        <button key={o.value} className={o.value === value ? 'active' : ''} onClick={() => onChange(o.value)}>
          {o.label}
        </button>
      ))}
    </div>
  );
}

/** 「Aa」浮层：翻页方式、字号、行高、段距、缩进、宽度、字体（可导入）、主题，改动立即生效。
 *  漫画固定夜间配色，换成自己的几项：看法（条漫 / 单页 / 双页）、条漫宽度、页漫的翻页方向 */
export default function SettingsPanel({ comic = false, comicModes = false }: {
  comic?: boolean;
  /** 这本漫画能不能换单页 / 双页：只有按页画的可以，条漫切片固定连续滚动，面板里不出现模式和方向 */
  comicModes?: boolean;
}) {
  const { settings, updateSettings } = useReader();
  const { fontSize } = settings;
  const comicMode = comicModes ? settings.comicMode : 'scroll';
  const fonts = useFonts();

  useEffect(() => {
    useFonts.getState().load().catch(() => {});
  }, []);

  const errText = (e: unknown) => (e instanceof Error ? e.message : String(e));

  // 先把字体读进来，确认能用再切过去，坏文件不会让正文闪一下又退回宋体
  const pickFont = async (id: string) => {
    const value: ReaderFontId = `${CUSTOM_FONT_PREFIX}${id}`;
    await fonts.ensure(value);
    if (useFonts.getState().ready[id]) updateSettings({ fontFamily: value });
    else message.error('这个字体文件无法使用，换一个试试');
  };

  const importFont = async () => {
    try {
      const font = await fonts.importFont();
      if (font) await pickFont(font.id);
    } catch (e) {
      message.error(errText(e));
    }
  };

  const removeFont = async (id: string) => {
    if (settings.fontFamily === `${CUSTOM_FONT_PREFIX}${id}`) updateSettings({ fontFamily: 'serif' });
    await fonts.remove(id).catch((e) => message.error(errText(e)));
  };

  return (
    <div className="reader-settings">
      {!comic && (<>
      <div className="rs-row">
        <span className="rs-label">翻页</span>
        <Seg options={READING_MODES} value={settings.readingMode} onChange={(readingMode) => updateSettings({ readingMode })} />
      </div>
      <div className="rs-row">
        <span className="rs-label">字号</span>
        <div className="rs-stepper">
          <button disabled={fontSize <= FONT_SIZE.min} onClick={() => updateSettings({ fontSize: fontSize - 1 })}>
            <MinusOutlined />
          </button>
          <span className="rs-value">{fontSize}</span>
          <button disabled={fontSize >= FONT_SIZE.max} onClick={() => updateSettings({ fontSize: fontSize + 1 })}>
            <PlusOutlined />
          </button>
        </div>
      </div>
      <div className="rs-row">
        <span className="rs-label">行距</span>
        <Seg options={LINE_HEIGHTS} value={settings.lineHeight} onChange={(lineHeight) => updateSettings({ lineHeight })} />
      </div>
      <div className="rs-row">
        <span className="rs-label">段距</span>
        <Seg options={PARA_SPACINGS} value={settings.paraSpacing} onChange={(paraSpacing) => updateSettings({ paraSpacing })} />
      </div>
      <div className="rs-row">
        <span className="rs-label">缩进</span>
        <Seg
          options={INDENTS}
          value={settings.indent ? 'on' : 'off'}
          onChange={(v) => updateSettings({ indent: v === 'on' })}
        />
      </div>
      </>)}
      {comic && comicModes && (
        <div className="rs-row">
          <span className="rs-label">模式</span>
          <Seg options={COMIC_MODES} value={settings.comicMode} onChange={(mode) => updateSettings({ comicMode: mode })} />
        </div>
      )}
      {comic && comicMode !== 'scroll' ? (
        <div className="rs-row">
          <span className="rs-label">方向</span>
          <Seg
            options={COMIC_DIRS}
            value={settings.comicRtl ? 'rtl' : 'ltr'}
            onChange={(v) => updateSettings({ comicRtl: v === 'rtl' })}
          />
        </div>
      ) : (
      <div className="rs-row">
        <span className="rs-label">宽度</span>
        {comic ? (
          <Seg options={COMIC_WIDTHS} value={settings.comicWidth} onChange={(comicWidth) => updateSettings({ comicWidth })} />
        ) : (
          <Seg options={PAGE_WIDTHS} value={settings.pageWidth} onChange={(pageWidth) => updateSettings({ pageWidth })} />
        )}
      </div>
      )}
      {comic && (
        <dl className="rs-keys">
          {(comicMode === 'scroll' ? [
            ['空格', '下翻一屏'], ['← →', '上 / 下一话'], ['+ −', '调宽度'],
          ] : [
            ['← → 空格', '翻页'], ['Home End', '首 / 末页'], ['[ ]', '上 / 下一话'],
          ]).concat(comicModes ? [['M', '换模式']] : [], [['F', '全屏'], ['T', '目录'], ['B', '书签']]).map(([k, v]) => (
            <div key={k}><dt>{k}</dt><dd>{v}</dd></div>
          ))}
        </dl>
      )}
      {!comic && (
        <div className="rs-row">
          <span className="rs-label">字体</span>
          <Seg options={FONTS} value={settings.fontFamily} onChange={(fontFamily) => updateSettings({ fontFamily })} />
        </div>
      )}
      {!comic && (
        <div className="rs-row">
          <span className="rs-label" />
          <div className="rs-fonts">
            {fonts.list.map((f) => (
              <span key={f.id} className={`rs-font${settings.fontFamily === `${CUSTOM_FONT_PREFIX}${f.id}` ? ' active' : ''}`}>
                <button className="rs-font-name" title={f.name} onClick={() => pickFont(f.id)}>
                  {f.name}
                </button>
                <button className="rs-font-del" title="删除这个字体" onClick={() => removeFont(f.id)}>
                  <CloseOutlined />
                </button>
              </span>
            ))}
            <button className="rs-font-add" onClick={importFont}>
              <PlusOutlined /> 导入字体
            </button>
          </div>
        </div>
      )}
      {!comic && (
        <div className="rs-row">
          <span className="rs-label">主题</span>
          <div className="rs-themes">
            {THEMES.map((t) => (
              <button
                key={t.value}
                className={`rs-theme${t.value === settings.theme ? ' active' : ''}`}
                onClick={() => updateSettings({ theme: t.value })}
              >
                <span className="rs-swatch" style={{ background: t.swatch }} />
                <span className="rs-theme-name">{t.label}</span>
              </button>
            ))}
          </div>
        </div>
      )}
    </div>
  );
}

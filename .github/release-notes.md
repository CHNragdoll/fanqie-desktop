## 更新内容

### 新功能

- **短剧**：侧栏多了「短剧」。可以按榜单逛，也可以搜剧名或演员；看过的剧会出现在「继续看」里，下次从上次那一集接着看。播放器有弹幕、选集、倍速（0.75～2 倍）、清晰度切换和自动连播，画面四周有跟着画面变色的氛围光。快捷键：空格播放 / 暂停，← → 快退 / 快进 5 秒，↑ ↓ 换集，[ ] 调速，D 开关弹幕，E 选集，W 网页全屏，F 全屏，M 静音。短剧以游客身份访问，不使用番茄账号的登录信息（[27edc3e](https://github.com/MoYiC6/fanqie-desktop/commit/27edc3e)、[eb2d6d5](https://github.com/MoYiC6/fanqie-desktop/commit/eb2d6d5)）
- **发现页加书城频道**：在原来的推荐榜之外，新增经典、知识、听书、漫画、新上架五个频道，每个频道一套版式：经典是一本会翻页的古籍，听书是唱片台，漫画按杂志分镜排，知识是一份书单（[da76ed3](https://github.com/MoYiC6/fanqie-desktop/commit/da76ed3)、[b0e0b07](https://github.com/MoYiC6/fanqie-desktop/commit/b0e0b07)）
- **漫画阅读器重做**：新增单页和双页两种页漫模式，双页可以选从右往左的日漫顺序；条漫连续往下滚。界面改成暗场，控制条悬浮在画面上，底部有本话进度条（[e53753d](https://github.com/MoYiC6/fanqie-desktop/commit/e53753d)）
- **书架可以按小说、漫画筛选**（[d9450d6](https://github.com/MoYiC6/fanqie-desktop/commit/d9450d6)）
- **阅读页的书籍详情改成右侧抽屉**：不用退出正文就能看这本书的简介和信息（[4d52712](https://github.com/MoYiC6/fanqie-desktop/commit/4d52712)）

### 改进

- **翻页模式全屏时固定并排两页**：窗口放不下两页时把页收窄（[bc3d1fb](https://github.com/MoYiC6/fanqie-desktop/commit/bc3d1fb)）
- **免责声明更新**：补上红果短剧，范围扩到漫画、音频和短剧视频（[594cdf1](https://github.com/MoYiC6/fanqie-desktop/commit/594cdf1)）

> 1.2.1 及以后的版本会在应用内自动更新到这一版；1.2.0 及更早版本需要手动下载安装一次。

## 下载

| 系统 | 文件 |
| --- | --- |
| macOS（Apple 芯片） | `*-mac-arm64.dmg` |
| macOS（Intel） | `*-mac-x64.dmg` |
| Windows | `*-win-x64.exe` |
| Linux | `*-linux-x86_64.AppImage` |

## 首次打开

安装包没有用 Apple / 微软的开发者证书签名，首次打开需要手动放行：

- **macOS**：提示"无法验证开发者"时，在「系统设置 → 隐私与安全性」里点"仍要打开"。如果提示"已损坏，无法打开"，在终端执行 `xattr -cr /Applications/番茄小说.app`。
- **Windows**：SmartScreen 拦截时，点"更多信息 → 仍要运行"。
- **Linux**：执行 `chmod +x fanqie-desktop-*.AppImage` 后运行。

装好之后不用再手动下载新版：应用启动时会检查更新，确认后在后台下载安装，重启即生效（v1.2.1 起）。

## 免责声明

本项目是非官方第三方客户端，仅供学习与技术研究，严禁商用。使用前请阅读 [免责声明](https://github.com/MoYiC6/fanqie-desktop/blob/main/DISCLAIMER.md)。

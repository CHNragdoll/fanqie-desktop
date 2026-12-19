## 更新内容

### 新功能

- **书架显示读到第几章 / 共几章**：书架卡片在"读到：…"下面显示"255/403 章"这样的进度。登录番茄账号后，上次读完之后出了新章、还没读到最后一章的书，封面左上角会标"更新"（[69bd212](https://github.com/MoYiC6/fanqie-desktop/commit/69bd212)、[4a5b55c](https://github.com/MoYiC6/fanqie-desktop/commit/4a5b55c)，[#26](https://github.com/MoYiC6/fanqie-desktop/issues/26)）
- **阅读宽度新增"满屏"**：阅读页「Aa」面板的"宽度"里多了一档"满屏"，全屏时正文铺满窗口，不再两边留大片空白；翻页模式下窗口够宽时并排两页再铺满。默认宽度不变（[a405d08](https://github.com/MoYiC6/fanqie-desktop/commit/a405d08)，[#26](https://github.com/MoYiC6/fanqie-desktop/issues/26)）

### 问题修复

- **电脑上读的进度手机上看不到**：手机番茄 App 打开书时读的是 App 自己的进度，以前桌面版只同步了网页版的进度，所以电脑上读到哪，手机都不跟。现在换章时会同时上报给手机 App，手机上打开书就能跳到电脑上读到的章节；手机只在电脑上读得更新时才会跟过来。升级前读的进度不会自动补上，更新后在电脑上再翻一章即可（[4f42491](https://github.com/MoYiC6/fanqie-desktop/commit/4f42491)，[#26](https://github.com/MoYiC6/fanqie-desktop/issues/26)）
- **进度上传失败后不再重传**：换章时上传进度碰上断网、登录失效或中途关掉应用，以前就丢了；现在会在下次同步书架时自动补传。每次上传的结果也会写进日志，方便排查（[389a7ee](https://github.com/MoYiC6/fanqie-desktop/commit/389a7ee)、[4b0d156](https://github.com/MoYiC6/fanqie-desktop/commit/4b0d156)）
- **段评有计数，点开却是空列表**：部分章节段评接口返回错误时被当成"没有评论"。现在能正常加载段评列表，接口出错时也会直接显示错误原因（[fc66705](https://github.com/MoYiC6/fanqie-desktop/commit/fc66705)，[#27](https://github.com/MoYiC6/fanqie-desktop/issues/27)）
- **听书中途断流后一直转圈**：听书时网络抖动导致音频断开，以前换备用地址会从章节开头重播，备用地址也失败就一直转圈。现在会先换备用地址、再重新获取地址，都从断开的位置接着播，出错情况也会写进日志（[11108c9](https://github.com/MoYiC6/fanqie-desktop/commit/11108c9)、[1d71efc](https://github.com/MoYiC6/fanqie-desktop/commit/1d71efc)）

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

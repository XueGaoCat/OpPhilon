# 素材重画对照表

所有游戏内坐标的逻辑画布是 **1600 × 900**（1280×720 窗口按比例缩放）。替换素材时保持文件名、透明通道和大致宽高比即可；加载失败时部分 UI 会回退为纯色块，但章节/曲绘仍应保留对应文件。

## 1. 歌曲素材（最大头）

目录：`assets/songs/<三位编号>/`

| 文件 | 典型尺寸 | 用途 |
| --- | --- | --- |
| `cover.png` | 当前多为 2048×1080（宽幅） | 选曲页右侧斜切主视觉、谱面介绍页右侧封面、全局 Loading 页底图 |
| `blur.png` | 256×135 | 选曲/章节选择背景、谱面介绍/暂停背景、游玩背景（会再叠加暗化） |
| `thumb.png` | 512×270 | 设置-账号与统计中的背景选择页、部分卡片缩略图 |
| `EZ.json` / `HD.json` / `IN.json` / `AT.json` 等 | 谱面 JSON | 不是美术资源；由 `assets/catalog.json` 的 `charts[].path` 引用 |

- 曲绘主视觉是**最影响观感**的素材：选曲页、谱面介绍页和 Loading 页都直接铺它。
- 个别曲目/难度在 `catalog.json` 的 `charts[]` 里有独立的 `cover` / `blur` / `audio` 覆盖字段，重画时也要检查那些文件。
- 330 首歌曲全部位于 `assets/songs/000`–`assets/songs/329`；目录编号与 `catalog.json` 条目一一对应。

## 2. 全局 UI

目录：`assets/ui/`（共 548 张，部分为旧版遗留；下面是当前界面直接使用或动态拼名的关键文件）

### 2.1 必须优先重画

| 文件 | 用途 |
| --- | --- |
| `Phigros.png` | 标题/制作组/设置-其他页的 Phigros 字标 |
| `zh_CN.png` | Boot 后的启动标题画面（整张 16:9 位图） |
| `Logopit_1551599744471.png` | 最开始的开发/发行商 Logo 黑场 |
| `BG.png`、`BG #29092.png` | 标题 2.0/3.0 与 4.0 的背景、部分旧事件背景 |
| `AllSong.png`、`AllSongBlur.png` | 全部曲目卡（`assets/ui/` 下已有；`AllSongBlur` 也用于选曲/章节暗化背景） |
| `MainStoryLegacy.png` / `MainStoryLegacyBlur.png` | Legacy 章卡片与背景 |
| `MainStory5.png` … `MainStory9.png`、`MainStory8_2.png`、`MainStory8_0Blur.png` 等及对应 `*Blur.png` | 各主线章节卡与背景；`src/data.rs` 中 `Chapter.image` 为实际取用名 |
| `JoinQQGuildBanner.png`、`JoinQQGuildPromo.png` | 章节选择左下角 QQ 频道条幅及点击后的全屏页 |
| `back.png`、`setting.png`、`collection-file.png` | 左上返回、右下设置、收藏品角标（黑底上绘制成白色图标） |
| `sort.png`、`Random.png` | 选曲页排序、随机图标 |
| `Pause.png`、`retry.png`、`Resume.png` | 游玩左上暂停、暂停菜单重试/继续；`back.png` 同时用于暂停菜单返回 |
| `play.png` | 旧事件/部分页面上的播放箭头（选曲主播放键是代码画的三角） |
| `Button_Left.png`、`Button_Right.png`、`ScoreBar.png`、`songsNameBar.png`、`Setting #21627.png`、`Back #21625.png` | 旧版 Chronostasis / Glaciaxion 事件详情页 |
| `Chronostasis.png`、`ChronostasisBlur.png` | 旧版 Chronostasis 事件 |
| `IllustrationsCover.png`、`C9DifficultyBar.png`、`C9SongNameBG.png`、`Center.png`、`Gate_F.png`、`Gate_N.png`、`Gate_F_Light.png`、`Dome_BG.png`、`ch9_file_icon.png`、`life badge_000.png` 等 | 第八/九章章节选择、地图、解谜、终演界面（`src/caps.rs` 中大量引用） |
| `PopupBG0.png`、`PopupBG1.png`、`PopupButtonBGLine.png`、`collection-file.png` | 解谜/收集品弹窗 |
| `F15F.png`、`V15FC.png`、`V.png`、`S.png`、`A.png`、`B.png`、`C.png`、`F.png`、`φ.png` | 成绩等级/全连/φ 等级；可重画为金色 φ 徽章风格 |
| `Tap2.png`、`Tap2HL.png`、`Drag (1).png`、`DragHL.png`、`Flick2.png`、`Flick2HL.png`、`Hold.png`、`Hold_Head.png`、`Hold_End.png`、`Hold2HL_0.png`、`Hold2HL_1.png` | 游玩音符与高亮状态（建议保持透明背景和原始像素比例） |
| `perfect_00080.png` … `perfect_00107.png` | 金色 Perfect 打击特效 28 帧（60fps，256×256） |
| `great_00080.png` … `great_00107.png` | 蓝色 Great/Good 打击特效 28 帧（60fps，256×256） |
| `HitFX_01.png` … `HitFX_29.png` | 设置页校准动画的打击特效（部分旧版界面也使用） |

### 2.2 角色/章节动态引用

- 章节卡按 `assets/catalog.json` 中每首歌的 `chapter` 生成章节，实际图片名来自 `src/data.rs` 的映射；`*Blur.png` 是背景图。**如果新增或改名章节图，请同时检查这两个文件。**
- 头像：`assets/avatars.json` 中列出的文件名即 `assets/ui/<name>.png`，由设置-账号与统计的头像选择页使用。
- 曲绘选择页（屏幕 `43`）：`assets/ui/` 下 330 首 `thumb.png` 的拼图，以及 `IllustrationsCover.png` 作为标题栏。
- 第八章/第九章大量图片名在 `src/caps.rs` 和 `src/events.rs` 中以字符串出现；可用 `grep -o '"[^"]*\.png"' src/*.rs` 辅助核对。

## 3. 字体

| 文件 | 用途 |
| --- | --- |
| `assets/font/regular.ttf` | 正文、标题、按钮 |
| `assets/font/medium.ttf` | 场景标题、段落强调 |
| `assets/font/bold.ttf` | 分数与数字（`num()`） |

请使用可再分发的中文字体替换并保留原文件名；若字形数量变化，运行 `cargo run -- --gallery` 检查是否有缺字。

## 4. 音效与音乐

- 歌曲音频：`catalog.json` 的 `audio` 字段一般指向 `D:/Phigros/AudioClip/...wav`。运行环境可用 `PHIGROS_ASSETS` 环境变量重定向到自己的素材根目录，例如：
  ```powershell
  $env:PHIGROS_ASSETS='E:\OpPhilon\assets'
  ```
  代码会找 `<PHIGROS_ASSETS>/AudioClip/<原文件名>`。若直接放本地，可把音频复制到 `assets/AudioClip/` 并保持文件名。
- 短音效：`assets/sfx/*.wav`，包括 `Tap1`…`Tap7`、`HitSong0/1/2`、`Calibration`、`Tap`、`songInfoShow/Hide` 等。当前文件是从原 APK 导出的 WAV，重画/替换时保持同名。
- 视频：`assets/video/*.mp4` 用于事件过场（`Spas_Unlock`、`Iga_Main`、`Iga_Loop`、`TimeReverse_Video`、`Rrharil_Unlock`、`321_Unlock_Final_Plus`、`QD`、`ToPhase2`、`AfterDeductionVideo` 等）。这是 4.1.0 解包素材；重画时可直接替换同名 MP4。

## 5. 重画后的核对流程

1. 只替换素材，不改文件名；先运行 `cargo run --release -- --mute`。
2. 进入游戏后按 `F1` 逐个点场景；重点看 `06 章节选择`、`07 选曲`、`12 游玩`、`40 暂停`、`41 重演`、`43 曲绘` 和 `44 课题选曲`。
3. 或者运行 `cargo run -- --gallery --mute`，检查 55 张 `preview/*.png`；重点看 `preview/page-loading.png`、`preview/page-ready.png`、`preview/chapters-8.png`、`preview/chapters-9.png`、`preview/settings-*.png`。
4. 如果曲绘被异常裁切：`cover.png` 最好保持 16:9 宽幅，`thumb.png` 保持 16:9，`blur.png` 保持低分辨率模糊图，不要把 UI 文字烘焙进 `blur.png`。
5. 替换字体后如果标题缺字或溢出，优先检查 `medium.ttf` 和 `regular.ttf`；分数数字用 `bold.ttf`。

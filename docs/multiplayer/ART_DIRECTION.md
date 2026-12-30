# 多人联机界面概念稿

当前使用[房主选曲图](selection.png)、[自定义谱面中转房间图](room-relay.png)和[三人结算图](results.png)。全部由内置图像生成工具制作。房间码、玩家、头像、曲目、谱面 ID 和包大小均为示意。界面流程及点击范围以[交互设计](../MULTIPLAYER.md)为准。

## [房主选择谱面来源](selection.png)

基于中转版房间图编辑，将左侧成员列表改为曲目列表，展示三种来源和房主的上传入口。以下是实际编辑提示词。

> Use case: ui-mockup
>
> Image 1 is the edit target. Redesign this original rhythm game waiting room as the HOST'S song selection screen immediately preceding it. Create exactly one complete full-bleed 16:9 landscape in-game interface concept, no device bezel, no annotations. Keep its softly blurred dark petrol sea backdrop, faint triangular grid, angled translucent black panels with a consistent 15-degree slant from vertical, sharp geometric edges, professional bold sans-serif Chinese typography, clean margins. Preserve the solid black and white forms with restrained cyan highlights. Use the EXACT same right-hand ocean illustration, single sailboat under a gold crescent moon, title “Night Crossing”, caption “自定义谱面” and red “IN 14” badge. This is the host choosing to share this custom chart.
>
> Keep the top left back arrow and change the title to “多人联机  |  选择曲目”. Keep the upper right “房间码  K7M 4QH” and copy icon. 
>
> Entirely replace the left-hand player roster, avatars, crown and statuses with a polished SONG BROWSER.
>
> At the top of this left column show a single prominent horizontal tab strip with three generous, separate trapezoidal tabs in this order: “服务器曲库”, “Phira”, “自定义”. All three labels must be fully legible. First two tabs black with white text. Last tab “自定义” selected in white with black text and a thin bright cyan underline. Use space efficiently.
>
> Stack 4 large aligned slanted song rows beneath the tabs. Each has a small matching cover thumbnail at left, its title in the middle in bold, a difficulty badge on the right. First row dark: lavender mountain pass thumbnail, “High Pass”, blue “HD 10”. Second row selected in bright white: same ocean wave thumbnail, “Night Crossing” in black, red “IN 14”. Third row dark: red maple leaves thumbnail, “Scarlet Air”, red “IN 13”. Fourth row dark: green forest thumbnail, “Hollow Echo”, green “EZ 6”. Below this list, include a small outlined folder icon next to “从文件选择”. No people or player names.
>
> Bottom-right, under the song illustration and title panel, replace old hint with exactly “仅本房可用  ·  12.6 MB”. Large white slanted call-to-action button with a clean dark UPLOAD icon (arrow pointing up from a tray) and exact text “上传并选定”. Remove all waiting-room and download text. Straight baseline text, accurate Chinese labels, no extra characters, no sketchy strokes, no watermarks, no cropping.

## [在房间内下载房主分享的谱面](room-relay.png)

根据中转方案，右下角改为「房主分享 · 12.6 MB」和「下载谱面」。以下是基于房间初稿的实际编辑提示词。

> Use case: text-localization
>
> Image 1 is the exact edit target, an original 16:9 multiplayer rhythm game room screenshot. Change ONLY the two UI elements at the very bottom right beneath the “Night Crossing” song card, to show a guest downloading the chart from the host via the room server. Keep everything else unchanged.
>
> 1. Replace the small white instruction “选择与房主相同的谱面包” with exactly “房主分享  ·  12.6 MB”. Keep that line centered above the button and do not add anything else.
>
> 2. In the large white slanted button, replace “导入谱面” with exactly “下载谱面”, and replace the folder icon with a clean black download icon (arrow pointing down into a tray).
>
> Preserve the full 16:9 frame, original margins, all other Chinese characters, letter spacing, avatars, crown, ready checks, selected Pigeon (我) 缺少谱面 row, room code K7M 4QH, faint triangular grid, wave and sailboat artwork, title, red IN 14 badge, and the styling and position of the white button. Do not crop or redesign other parts of the UI.

## [房间初稿，已由中转版取代](room.png)

此图仅作为编辑底图存档。现行方案中，成员可以直接下载，无需手动选择原始文件。

以下为实际生成提示词。

> Use case: ui-mockup
>
> Asset type: one polished, full-bleed 16:9 landscape in-game screenshot concept for OpPhilon, a Chinese mobile rhythm game's multiplayer room. Show exactly ONE interface, no device, no framing, no browser, no annotations.
>
> Visual style: precise 2D game UI with restrained graphic design. Full-screen softly blurred midnight blue and teal sky backdrop with sparse, very subtle thin triangular grid lines. Large black translucent parallelograms with perfectly parallel -15 degree side cuts leaning to the right, thin white rules, a few cyan-blue details. Use white Noto Sans SC, regular/medium weight, crisp horizontal Chinese text, clean alignment. No rounded corners, no glowing effects or futuristic circuit decorations.
>
> Top row: simple white back arrow in a black wedge at far left, next to the big title “多人联机” and smaller “同谱对战”. At top right a black slanted bar carries “房间码  K7M 4QH” with a small copy icon.
>
> Main composition: left 46% a vertically stacked list of four wide dark diagonal seat strips with airy spacing and title “房间成员  3/4”. Each occupied row has a unique original geometric landscape avatar at its left edge and a small status at its right edge. First row “Kite” with a small crown icon, cyan check and “已准备”. Second row “Mori”, cyan check and “已准备”. Third row is local player “Pigeon  (我)”, with a bright white selected row, dark type, and warm amber small warning triangle next to “缺少谱面”. Fourth seat is faint, an empty slot with a plus and “邀请好友”. No extra numbers.
>
> Right side: a large landscape -15 degree slashed rectangular album cover of a tiny white sailing boat beneath monumental icy teal waves and a golden crescent moon, stylized high-end Japanese album illustration, no lettering inside it. Beneath it, a dark title strip “Night Crossing” in large white type and “自定义谱面” beneath, and a single sharp red slanted difficulty badge “IN 14” on the right. At bottom right, one large easy-to-tap white parallelogram with black text “导入谱面” and a small black folder icon. Above this button, in smaller white text “选择与房主相同的谱面包”. Leave atmospheric negative space around the compositions.
>
> All labels in Simplified Chinese exactly as supplied. Do not include any other text, logos, watermark, device chrome, QR code, or debug UI. The four player strips and the right illustration share the same diagonal axis.

## [三人结算](results.png)

以下为在房间图基础上使用的编辑提示词。

> Use case: ui-mockup
>
> Image 1 is an edit target, the waiting room of an original Chinese-language rhythm game. Redesign it as the POST-MATCH RESULTS screen of the SAME 3-player match. Keep the exact 16:9 full-bleed screenshot, same softly blurred dark blue-green sea, faint triangular grid backdrop, crisp white Noto Sans SC, sharp translucent black parallelograms, cyan highlights, -15 degree slants (15 degrees off vertical), the same three geometric avatars and the same illustration of the tiny sailboat beneath a huge teal wave and crescent moon. Preserve the game’s spacious 2D visual language with no rounded corners.
>
> Replace the former lobby text, room code, invite row, member statuses and import controls completely. No empty seats. No device, no title outside the screen, no annotations, no extra text.
>
> Top bar with a back arrow at upper left, then large “多人结算” and smaller “同谱对战”. Top right a restrained dark button reading “个人详情”.
>
> Left side 57% of screen: a legible leaderboard with three wide separated horizontal slanted rows. Single heading “本局排名”. Left-align the ranks 1 2 3, then small landscape avatars and player names; right-align each large score and a smaller accuracy directly below that score. Use these exact scores and names, displayed once each:
>
> 1     Mori        998110     99.79%
>
> 2     Pigeon  (我)        996850     99.65%
>
> 3     Kite        986800     99.20%
>
> Mori has the green mountain lake avatar. Pigeon has the lighthouse avatar, and ONLY this second-place player gets a white row with dark text and a thin cyan left accent. Kite has the snowy peak avatar. Ranks one and three have black translucent strips, no medal icons. Beneath the leaderboard, modest text “距第一名 1260 分”, highlight 1260 in cyan.
>
> Right side 41%: the same square-ish cutout of the beautiful teal wave and sailboat artwork. Beneath it a dark song name strip “Night Crossing” with a red “IN 14” difficulty badge on its right. A strong large white action button with black text “再来一局” at bottom right and a smaller black button “回到房间” immediately to its left. Use only the exact Simplified Chinese wording and numerals provided. No repeated elements or unrelated numbers.

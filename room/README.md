# OpPhilon 独立联机服务

## 第一次开服

1. 把 `OpPhilon-Server.exe` 放到可写目录，双击启动。第一次启动会在程序旁创建 `server.json`，已有文件会原样保留。
2. 默认只监听本机 `127.0.0.1:19790`。在同一台电脑上打开游戏，展开「全部歌曲」，点击「课题模式」左边的「多人联机」，输入这个地址即可创建房间。没有章节包也能使用内置的两张节拍练习谱。
3. 给局域网好友使用时，把 `bind` 设成电脑的局域网 IP 和端口，例如 `192.168.1.20:19790`。好友在游戏里填实际地址，再输入房间码。只在可信网络中开放访客服务。若桌面游戏已启动本机服务，请先关闭它或另选端口。
4. 修改配置或增减曲库文件后，关闭并重启服务器。服务重启会结束当前所有房间和登录会话。启动失败时，在程序目录打开 PowerShell 执行 `./OpPhilon-Server.exe` 查看原因。

`server.example.json` 是空白示例。运行时读取的是 `server.json`，路径相对于配置文件目录解析。Windows 路径可以写成 `D:/Charts`。

```json
{
  "bind": "127.0.0.1:19790",
  "charts": "RoomCharts",
  "assets": "",
  "chartbot_key_file": "",
  "bot_addr": "127.0.0.1:19791",
  "uapis": {
    "api_key": "",
    "use_guest_quota": false
  }
}
```

## 服主在哪里填 API Key

打开 `server.json`，把密钥本身填到 `uapis.api_key` 的引号内，保存后重启。无需填写 Bearer 前缀。控制台会显示审核模式，不打印密钥。也可以设置服务进程的环境变量 `OPPHILON_UAPIS_KEY`，非空环境变量优先。请把包含密钥的配置留在服务端，分享服务器时只分发空白示例。

| 设置 | 发言处理 |
| --- | --- |
| 密钥为空，`use_guest_quota` 为 `false` | 只在本服处理消息，不调用外部接口 |
| 填写密钥 | 优先使用访客额度，用尽后使用 API Key。无需另开 `use_guest_quota` |
| 密钥为空，`use_guest_quota` 为 `true` | 仅使用访客额度，用尽后暂停发言，恢复后自动继续 |

启用审核后，服务端启动时会匿名查询访客余额。控制台显示本月剩余积分、总额度和下一次审核方式。之后根据每次[快速敏感词检查](https://uapis.cn/docs/api-reference/post-sensitive-word-quick-check)的响应更新，无需单独扣分查询。访客余额未知时仍先匿名审核。每月重置后，下一条消息自动恢复匿名审核。

按 [UAPIS 额度说明](https://uapis.cn/docs/api-reference/faq)，同一出口 IP 共享每月 1,500 访客积分，登录账户每月有 3,500 免费积分。通常每次检测消耗 1 积分，实际额度以接口返回为准。使用 Key 后可能消耗账户资源包或余额。只有接口明确提示访客月额度耗尽时，才会用 Key 重试当前消息一次。普通限流、超时或审核不通过均不会触发重试。

启用后，聊天框下方提示审核状态。只有玩家主动发送的消息正文进入接口。昵称、房间码、QQ 身份、谱面和成绩不会作为单独字段提交。请勿在消息中填写隐私信息。审核拒绝、超时、无可用额度或返回异常都不会广播该条，客户端保留草稿。审核不阻塞房间心跳和对局进度。每位玩家每 6 秒最多发 4 条，每条最多 128 个可显示字符。服务端每秒最多受理 4 条消息进行外部审核。

## 挂载曲库

- `charts` 指向常驻曲库。把 PEZ 或 ZIP 文件直接放进这个目录，使用含曲名、谱面和音频路径的标准元数据。单包上限 192 MiB。启动日志会提示被跳过的文件。
- `assets` 可指向完整 AssetsPack ZIP，或包含分章节 ZIP 的文件夹。例如服务器目录与 `AssetsPacks` 并列时填写 `../AssetsPacks`。留空时会检查 `RoomCharts/AssetsPacks`。不需要解压底包。仅挂载你可以向房间成员分享的内容。
- 控制台的 charts 统计包括每个难度和分支，客户端会把同曲的多个难度归到一行。选中分包曲目时，服务只打包所选谱面、对应音频、必要的噪域数据和说明文件，不传整章或曲绘。
- 选曲人分享自定义谱面需要确认。服务器只中转当前房间需要的文件。客户端正常完赛、中途退出、换曲或离房时释放接收的临时音频和谱面。已安装的文件和曲绘不在删除范围。再来一局会重新获取需要的文件。Phira 走客户端按 ID 直连下载。
- 房间日志只在内存保留最近 120 条。新成员能看到还在保留期内的记录。房间解散后清空。服务端没有聊天数据库。

## 可选 QQ 登录

默认是访客模式。启用 QQ 验证后，玩家连接房间前需要先完成一次 QQ 配对。两种方式二选一：

### 内置 QQ（AuthBot）

同一个进程同时当联机服务器和 QQ 验证机器人，不需要额外启动 ChartBot。该功能由 `qq` 特性提供，AuthBot 发行版默认启用；普通 `OpPhilon-Server.exe` 默认未启用该特性，不要在它的配置里写 `qq` 段。如果某份 `OpPhilon-Server.exe` 是用 `qq` 特性构建的（例如服务器一键包），它同样读取 `qq` 段；凭据留空时会在启动时自动退回访客模式。`server.json` 增加：

```json
"qq": {
  "app_id": "你的AppID",
  "app_secret": "你的AppSecret",
  "transport": "websocket",
  "mode": "group",
  "groups": [],
  "group_number": "",
  "group_link": "",
  "bot_name": "",
  "identity_file": "qq.identity"
}
```

- `transport` 默认 `websocket`：服务端主动连接 QQ 机器人网关，不需要公网回调。填 `webhook` 时，QQ 回调 `https://你的域名/v1/qq`；反向代理要把该路径转发到本机房间端口。
- `mode` 为 `group` / `private` / `both`；`groups` 是群 `group_openid` 白名单，空数组允许机器人所在的所有群。
- `group_number`、`group_link`、`bot_name` 分别填写要在配对页展示的群号、加群链接和群内机器人名称，均可留空。群号填数字字符串，链接只接受 `https://qm.qq.com` 域名。点击群号复制，点击「加入QQ群」打开浏览器。
- `app_id` / `app_secret` 也可用环境变量 `OPPHILON_QQ_APP_ID` / `OPPHILON_QQ_APP_SECRET` 提供。`identity_file` 是本地派生身份密钥，首次运行自动创建，请备份。
- 在 QQ 开放平台给机器人开启相应的群聊/私聊消息与事件订阅。把机器人拉进群后，群成员 **@机器人直接发送游戏显示的验证码**（例如 `J4PV-K7FM`，不需要 `/opphilon` 前缀），回到游戏查看四位确认数字，再 **@机器人直接发送这四位数字** 即可。`取消`、`状态`、`下线` 也直接发送；旧的 `/opphilon ...` 写法仍然兼容。私聊模式同理，不需要 @。
- 设置了 `groups` 但收到未授权群的消息时，控制台会打印该群的 `group_openid`，可复制到白名单。

### 外部 ChartBot

使用外部 ChartBot 时，在 `server.json` 顶层的 `qq_contact` 对象中填写上述三个展示字段。只有 QQ 验证启用后才会发送给正在配对的客户端。

若使用已有的 ChartBot 进程，把 `chartbot_key_file` 指向与机器人配置相同的文件，例如 `E:/ChartBot/data/opphilon.key`。服务首次启动会创建这个文件，机器人还会在旁边维护 `.identity` 文件。请保护并备份它们。这个密钥与 UAPIS 密钥分开使用。

ChartBot 的 `config.json` 可加入以下四项。保留原有 QQ 凭据和其他配置。

```json
{
  "opphilon_addr": "127.0.0.1:19791",
  "opphilon_key_file": "data/opphilon.key",
  "opphilon_mode": "group",
  "opphilon_groups": []
}
```

群内先 @机器人并发送游戏显示的 `/opphilon ABCD-EFGH`，再用同一账号在同一个群发送 `/opphilon 确认 1234`。数字以自己游戏里显示的为准。可使用 `取消`、`状态`、`下线` 管理登录。只允许指定群时，在 `opphilon_groups` 填 QQ 机器人事件的 group_openid。空数组允许机器人可用的所有群。

## 连接与命令行

公网使用 HTTPS 反向代理，将游戏接口转到本机 19790 端口。代理需要支持 WebSocket 升级、HTTP PUT、GET 和 Authorization 请求头。按拟提供的谱面大小设置上传上限。外部 ChartBot 的 Bot 端口 19791 仅用于回环连接，请勿对外代理；内置 QQ 的 Webhook 回调入口是同一房间端口上的 `/v1/qq`。玩家在客户端显式填写公网 `http://` 地址时会先看到红色风险确认，接受后才能继续；请仅把这个入口用于开发测试。房间码便于好友找到房间，不能代替登录验证。游戏成绩由客户端判定，好友房不提供竞技反作弊保证。

```powershell
./OpPhilon-Server.exe --help
./OpPhilon-Server.exe --config ./new-server.json --init
./OpPhilon-Server.exe --config ./server.json --bind 127.0.0.1:19790
```

无参数时自动使用 EXE 旁的配置。显式传入其他启动参数时，如果仍需沿用已有配置，请同时使用 `--config`。命令行传入的相对路径按当前工作目录解析。`--init` 只创建新文件。

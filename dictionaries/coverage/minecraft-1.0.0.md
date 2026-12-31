# Minecraft 我的世界词库 · 1.0.0

2026-12-30 制作，词库 ID 为 `minecraft`。可直接[导入 4,463 条词库](../packs/minecraft-1.0.0.json)或[按主题查看拼音与权重](../sources/minecraft.tsv)。词库版本独立于游戏版本。本版同时收录两个版本的用语、旧称和部分教育版内容，不能据此判断某一版本是否能获得特定物品。

## 取材与许可

本词库由 SallosIME 根据中文 Minecraft Wiki 贡献者编写的下列页面整理，按 [CC BY-NC-SA 3.0](https://creativecommons.org/licenses/by-nc-sa/3.0/) 提供。保留署名、原始链接及修改说明，仅供非商业用途，改编后按相同方式共享。点击表中链接可回到核对时的修订版，页面历史中列有贡献者。本站点和词库均为非官方项目。

提取名称字段，去除版本脚注、表格标记、括注和重复项，按拼音输入习惯补充中文简称、药水变种、常用组合和玩家用语。未收录页面正文、图片、音频、命令脚本、游戏语言文件或用户存档。用仓库[基础拼音词表](../../crates/ime-core/data/README.md)辅助初注，按语境校读后设置权重。单字权重设为 55，降低对日常输入的影响。

## 收录核对

按表格从上到下去重。来源行只统计核对的名称列，不计表头、分隔行和共用名称的药水时长变体。“跳过”指没有生成候选的来源行。“首次收录”指该来源贡献的新增中文词数。同名方块与物品、跨版本重名和多张同名唱片只需要一个候选，个别标题会拆为多个短语。

| Wiki 页面与修订版 | 来源行 | 跳过 | 首次收录 |
| --- | ---: | ---: | ---: |
| [Java版数据值/方块ID](https://zh.minecraft.wiki/w/Java版数据值/方块ID?oldid=1553422) | 1311 | 0 | 1311 |
| [Java版数据值/物品ID](https://zh.minecraft.wiki/w/Java版数据值/物品ID?oldid=1553423) | 523 | 0 | 497 |
| [Java版数据值/实体ID](https://zh.minecraft.wiki/w/Java版数据值/实体ID?oldid=1552861) | 163 | 0 | 117 |
| [基岩版数据值/方块ID](https://zh.minecraft.wiki/w/基岩版数据值/方块ID?oldid=1542575) | 1536 | 26 | 314 |
| [基岩版数据值/物品ID/1.16.100后](https://zh.minecraft.wiki/w/基岩版数据值/物品ID/1.16.100后?oldid=1559532) | 650 | 15 | 76 |
| [基岩版数据值/实体ID](https://zh.minecraft.wiki/w/基岩版数据值/实体ID?oldid=1553674) | 148 | 5 | 22 |
| [方块](https://zh.minecraft.wiki/w/方块?oldid=1561101) | 1348 | 5 | 17 |
| [物品](https://zh.minecraft.wiki/w/物品?oldid=1561138) | 570 | 0 | 52 |
| [Java版数据值](https://zh.minecraft.wiki/w/Java版数据值?oldid=1561267) | 260 | 2 | 257 |
| [生物](https://zh.minecraft.wiki/w/生物?oldid=1560194) | 100 | 0 | 3 |
| [生物群系/ID/基岩版](https://zh.minecraft.wiki/w/生物群系/ID/基岩版?oldid=1553352) | 90 | 0 | 27 |
| [状态效果](https://zh.minecraft.wiki/w/状态效果?oldid=1560747) | 42 | 0 | 40 |
| [药水效果](https://zh.minecraft.wiki/w/药水效果?oldid=1552983) | 28 | 0 | 28 |
| [结构](https://zh.minecraft.wiki/w/结构?oldid=1563666) | 24 | 0 | 1 |
| [地形特征](https://zh.minecraft.wiki/w/地形特征?oldid=1559838) | 21 | 0 | 21 |
| [进度](https://zh.minecraft.wiki/w/进度?oldid=1562386) | 127 | 0 | 123 |
| [成就](https://zh.minecraft.wiki/w/成就?oldid=1553228) | 137 | 0 | 114 |
| [游戏规则](https://zh.minecraft.wiki/w/游戏规则?oldid=1557500) | 83 | 6 | 77 |
| **所选列表合计** | **7161** | **59** | **3,097** |

另补 44 条喷溅型与滞留型药水名称，以及 1,322 条游戏模式、战斗、自动农场、红石、联机、光影、模组、指令等相关用语。补充时参考[教程](https://zh.minecraft.wiki/w/教程?oldid=1563766)、[红石电路](https://zh.minecraft.wiki/w/红石电路?oldid=1558360)、[命令方块](https://zh.minecraft.wiki/w/命令方块?oldid=1554358)、[资源包](https://zh.minecraft.wiki/w/资源包?oldid=1525576)、[数据包](https://zh.minecraft.wiki/w/数据包?oldid=1558244)、[附魔](https://zh.minecraft.wiki/w/附魔?oldid=1562183)、[交易](https://zh.minecraft.wiki/w/交易?oldid=1558195)、[酿造](https://zh.minecraft.wiki/w/酿造?oldid=1560833)、[村民](https://zh.minecraft.wiki/w/村民?oldid=1557788)、[红石元件](https://zh.minecraft.wiki/w/红石元件?oldid=1552972)、[命令](https://zh.minecraft.wiki/w/命令?oldid=1556483)、[合成](https://zh.minecraft.wiki/w/合成?oldid=1559111)、[游戏模式](https://zh.minecraft.wiki/w/游戏模式?oldid=1555969)、[物品栏](https://zh.minecraft.wiki/w/物品栏?oldid=1553328)、[锻造模板](https://zh.minecraft.wiki/w/锻造模板?oldid=1559933)。部分名称也与 [Minecraft 官方主世界指南](https://www.minecraft.net/zh-hans/article/exploring-minecraft)、[棘巧试炼](https://www.minecraft.net/zh-hans/updates/tricky-trials)及 [Microsoft 命令方块文档](https://learn.microsoft.com/zh-cn/minecraft/creator/documents/commandblocks)交叉核对。

### 本次核对的列表

- 方块与物品页包括常规条目、技术性方块、刷怪蛋、教育版专有项及已移除列表。基岩版物品 ID 表采用 1.16.100 后的表。
- Java 版数据值总页包括 43 项魔咒、68 项生物群系、3 个维度、22 项生成结构，以及村民类型、职业和部分动物变种或颜色。基岩版群系另核对 90 行。生物页核对平台可用性表，结构页核对按生成位置划分的列表。
- 状态效果 42 项，药水效果 28 个名称。进度覆盖五个主分类，成就取各分类的中文名称。游戏规则只取有显示名的项目。
- 这是一套面向拼音输入的常用及专有名词词库。Wiki 正文、全部历史快照、愚人节版本、所有第三方模组、命令 ID 和方块状态排列不在清单内。

### 转写与未收录项

- 输入组件只接受 1 至 12 个汉字。TNT、NPC 分别转写为“炸药”“非玩家角色”。带数字的部分标题改用中文数字。三条超长墙面告示牌名称省去“墙上的”中的“的”。唱片按“音乐唱片”合并。特殊英文名不作为键入码。带标点的进度与成就去除标点，过长的泡菜成就拆分为短语。
- 基岩版三张 ID 表共跳过 46 个未使用、未知、保留或测试项。方块页另有 5 个无中文名的内部标识行。猫和兔子变种中的 `Jellie` 与 `Toast兔` 未擅译。6 个过长的游戏规则显示名未作为整句收录，涉及方块、生物和炸药爆炸掉落、末影珍珠以及两种模式下的传送门等待时间。
- “重生锚”读 `chong sheng mao`，“重锤”读 `zhong chui`，“铁傀儡”读 `tie kui lei`，“恶魂”读 `e hun`，“鞘翅”读 `qiao chi`，“绿宝石”读 `lv bao shi`。同音词优先“凋灵”“黏性活塞”“记分板”，保留“凋零”“粘性活塞”“计分板”。

## 版本记录

| 版本 | 日期 | 词条 | SHA-256 |
| --- | --- | ---: | --- |
| 1.0.0 | 2026-12-30 | 4,463 | `60ccc572780a6a16a29f817a74cb24eb243296938fd0a1c1a50515f366fe2b04` |

更新时保留这个版本的清单和包。按[维护步骤](../README.md)更新源文件、版本、目录和精选引用，新增版本的收录核对记录。

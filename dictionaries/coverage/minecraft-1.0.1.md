# Minecraft 我的世界词库 · 1.0.1

[导入词库](../packs/minecraft-1.0.1.json) · [两版参考索引](../versions/minecraft/1.0.1.json) · [词条、拼音与权重](../sources/minecraft.tsv) · [原始 Wiki 清单](minecraft-1.0.0.md)

2026-12-30 核对。词库 ID 仍为 `minecraft`，安装一次即可使用两版用语。1.0.1 为原来的 4,463 条词添加游戏版本标记，保留 1.0.0 的词条、拼音和权重。升级沿用原开关。

| 独立维护记录 | 系列标签 | Deep Freeze 内容版本 | 参考正式版 | 补丁公告日期 | 核对重点 |
| --- | --- | --- | --- | --- | --- |
| [Java 版](../versions/minecraft/java/26.4.1.json) | `26.4.x` | [26.4](https://www.minecraft.net/en-us/article/minecraft-java-edition-26-4) | [26.4.1](https://www.minecraft.net/en-us/article/minecraft-java-edition-26-4-1) | 2026-12-17 | Java 版数据值、进度、数据包 |
| [基岩版](../versions/minecraft/bedrock/26.71.json) | `26.7x` | [26.70](https://feedback.minecraft.net/hc/en-us/articles/50315932701837-Minecraft-Bedrock-Edition-26-70-Changelog) | [26.71](https://feedback.minecraft.net/hc/en-us/articles/51139845580557-Minecraft-Bedrock-Edition-26-71-Hotfix-Changelog) | 2026-12-15 | 基岩版数据值、群系、成就、行为包 |

系列标签是本项目的检索约定，`x` 代表变动的数字。正式版本号始终按字符串保存，保留基岩版 `26.70` 末尾的零。两版分别参考各自的更新公告和原词库使用的中文 Wiki 修订页。补丁号用于标记核对进度，冰封洞穴、冻尸、冰晶、浮冰砖等名称按内容版本核对。

## 如何单独更新一版

1. 查看对应平台的正式公告。将新记录放在 `versions/minecraft/java/<游戏版本>.json` 或 `versions/minecraft/bedrock/<游戏版本>.json`。仅修复问题时可沿用原内容版本。新内容发布时更新该平台的来源、示例和词条。
2. 在 [minecraft.json](../sources/minecraft.json) 更新对应的描述和检索标签，记录未变化的平台沿用原文件。仅更新参考信息递增 PATCH，新增词条递增 MINOR。按[维护步骤](../README.md#维护者工作流)生成新包，更新精选引用。
3. 新建 `versions/minecraft/<词库版本>.json`，在 `editions` 中只改本次更新平台的版本号。同步记录新包的版本、条数和 SHA-256，保留旧清单和包。运行目录与精选测试。

## 核对范围

两份记录中的 `content_examples` 和 `edition_examples` 是用于检查词库覆盖情况的样例。原词库同时包含旧称、教育版内容和社区用语。共用名称按首次出现的来源分组，不能根据 TSV 分组判定某词为某一版独有。各页署名、转写与例外详见[原始收录说明](minecraft-1.0.0.md)。

词库署名中文 Minecraft Wiki 贡献者、SallosIME，采用 [CC BY-NC-SA 3.0](https://creativecommons.org/licenses/by-nc-sa/3.0/)，限非商业使用并以相同方式共享。

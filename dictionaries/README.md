# SallosIME 扩展词库

以词库为单位安装、更新和启用。主程序版本和每套词库的版本相互独立。基础拼音词表始终可用。扩展包只有数据，不包含脚本、字体或二进制插件。

## 使用

[鸣潮 Wuthering Waves 1.0.0](packs/wuthering-waves-1.0.0.json) 收录 4,730 条，参考游戏 **4.x 系列的 4.0「归于暮乡的旧痂」**。可搜索「鸣潮」、`WuWa`、`4.x` 或 `4.0`。试打「共鸣解放」可用 `gongmingjiefang`、`gmjf` 或 `gongmingjf`。按 CC BY-NC-SA 4.0 提供，仅限非商业使用。查看[分组词条](sources/wuthering-waves.tsv)、[逐版新增清单](versions/wuthering-waves/1.0.0.json)或[覆盖范围和升级示例](coverage/wuthering-waves-1.0.0.md)。

[Minecraft 我的世界 1.0.1](packs/minecraft-1.0.1.json) 收录 4,463 条，分别参考 [Java 版 26.4.1](versions/minecraft/java/26.4.1.json) 和[基岩版 26.71](versions/minecraft/bedrock/26.71.json)。共用一个安装包，可搜索 `MC`、`Java版 26.4.1` 或 `基岩版 26.71`。支持全拼、首字母和混拼，例如「红石中继器」可用 `hongshizhongjiqi`、`hszjq` 或 `hongshizjq`。此包采用 CC BY-NC-SA 3.0，仅限非商业使用。详见[分版维护步骤](coverage/minecraft-1.0.1.md)、[Wiki 覆盖清单与例外](coverage/minecraft-1.0.0.md)和[分组词条](sources/minecraft.tsv)。

[软件工程与编程 1.1.0](packs/software-1.1.0.json) 收录 1,802 条中文术语。可在精选中搜索 `Rust` 或 `Java`。已有 1.0.0 的用户可直接更新或导入新包，保留启用状态。英文标签用于查找词库。查看[分组词条、注音与权重](sources/software.tsv)或[版本记录与来源](SOURCES.md)。

在「词库管理」里打开「精选」即可离线添加样例。也可直接选择「导入词库」，从 [packs](packs/) 选取单个 JSON 文件。首次安装默认停用，在「已安装」点击「启用」。同 ID 升级会保留原开关，只接受更高正式版。按词库名称、作者、描述、ID 或标签搜索，多个关键词以空格分隔，需要全部匹配。

单个词库可从「已安装」导出。要连同启用状态整体迁移，请到「输入设置」使用「仅导出词库」和「还原词库集合」。还原集合会替换所有已安装扩展，允许回退到备份中的版本。启停、删除词库不会自动清理已经记住的个人词。

## 维护者工作流

新建和更新游戏词库**必须记录参考游戏版本**。标签包含“游戏”、系列号和具体版本，描述标明各平台的具体版本及已知标题。按[词库维护 Skill](../skills/sallos-ime-dictionaries/SKILL.md#游戏词库必须记录参考游戏版本)在 `versions/<id>/<词库版本>.json` 归档来源、核对日期和包信息。单条更新线参考[鸣潮](versions/wuthering-waves/1.0.0.json)，独立更新的平台按 [Minecraft](versions/minecraft/1.0.1.json) 分开记录。游戏版本用字符串保留末尾零。仅更新参考信息递增词库 PATCH。客户端仍按词库 SemVer 升级，导入时选择 `packs/` 中的文件。

1. 先查 [来源与许可](SOURCES.md)。在 `sources/` 中为每个主题维护同名的 `<id>.json` 和 `<id>.tsv`。使用 UTF-8、LF 换行和实际 Tab 分隔列。收词时按公开来源核对含义、读音和再分发条件。
2. 更正注音或调整权重递增 PATCH，扩充条目递增 MINOR，破坏已有约定时递增 MAJOR。旧版包保留，禁止改写已存在的版本。新包可以从 `1.0.0` 起步。
3. 在项目根目录运行以下指令。Python 3.10 以上即可，不需要第三方包。

```powershell
python -X utf8 skills/sallos-ime-dictionaries/scripts/catalog.py --root dictionaries
# 游戏词库先按 index.json 补齐版本清单中的条数和 SHA-256
python -X utf8 skills/sallos-ime-dictionaries/scripts/catalog.py --root dictionaries --check
cargo test --locked -p sallos-ime-server --test catalog
```

4. 检查 `index.json`、新包和来源变更。更新桌面精选词库时，同步修改 [SAMPLES](../src/dictionaries.rs) 指向的版本，运行 `cargo test --locked -p sallos-ime dictionaries::tests::scoped_urls_and_embedded_packs` 核对内嵌包和目录。
5. 使用桌面端导入，抽测同音词、全拼、首字母、混拼和启停，再将经过审核的公开数据放到目标 GitHub 仓库的默认分支。独立仓库也需保留顶层 `dictionaries/` 路径，生成器可以从已安装的 [Skill](../skills/sallos-ime-dictionaries/SKILL.md) 运行。公开内容不得包含个人备份、使用记录、姓名簿或用户的私有词库。

## 文件规范 v1

元数据独立保存在 `sources/<id>.json`，所有字段必填。各类 JSON 都拒绝未定义字段。以下是有效的单包示例，`meta` 对应源文件的完整内容。

```json
{
  "schema": 1,
  "meta": {
    "id": "robot-tools",
    "title": "机器人调试",
    "version": "1.0.0",
    "author": "SallosIME",
    "license": "CC0-1.0",
    "source": "original",
    "description": "机械臂调试术语",
    "tags": ["机械臂", "标定"]
  },
  "entries": [
    {"text": "手眼标定", "pinyin": "shou yan biao ding", "weight": 870}
  ]
}
```

| 字段 | 规则 |
| --- | --- |
| `id` | 1 至 48 个小写英文字母、数字或中划线，中划线不能连续或出现在两端 |
| `version` | 不超过 32 字符的 `MAJOR.MINOR.PATCH`，不加 v、前导零、预发布及构建后缀 |
| `title`、`author`、`license` | 各自最多 40、60、80 字符，注明实际维护者和授权 |
| `source`、`description`、`tags` | 原创填 `original`，引用填 HTTPS 来源，最多 400 字符。说明最多 180 字符。标签最多 12 个，每个最多 24 字符 |
| `text`、`pinyin` | 1 至 12 个汉字，每字一个小写无声调音节，ü 写成 v，音节间只用一个半角空格。允许同词异音，同词同音只能出现一次 |
| `weight` | 1 到 1000 的整数，越大越靠前。不同包同词同音取较高权重，个人记忆单独参与排序 |

对应 TSV 的一行如下。可以使用 `#` 开头的独立注释行，不能加表头。拼音必须存在于 [音节表](../crates/ime-core/data/syllables.txt)。自动检查只验证合法音节和数量，作者负责核对多音字。

```text
手眼标定	shou yan biao ding	870
```

| 文件 | 结构与容量 |
| --- | --- |
| `packs/<id>-<version>.json` | 上述单包结构，1 到 20,000 词，最多 4 MiB |
| `index.json` | `{"schema":1,"dictionaries":[{"meta":{…},"count":1,"sha256":"…"}]}`。每个 ID 一条，最多 4,096 套、2 MiB |
| 本机词库集合 | `{"schema":1,"packs":[{"enabled":true,"pack":{…}}]}`。最多 512 套、合计 120,000 词、16 MiB。集合不用于公共目录 |

## GitHub 源

桌面端「词库管理 → GitHub」填写 `owner/repo`，可保存默认源。开发默认值为 `Sa11os/SallosIME`，也可在编译时设置 `SALLOS_IME_DICTIONARIES`。只有在目标默认分支实际发布目录后才能下载。点击「获取目录」时读取 `https://raw.githubusercontent.com/owner/repo/HEAD/dictionaries/index.json`，点击「下载」或「更新」时从同一源按 ID、版本拼出包路径。没有分支、鉴权参数或自定义下载 URL。搜索在本机执行。

客户端下载前限制域名与大小，拒绝重定向，按包文件的**原始字节**核对小写十六进制 SHA-256、全部元数据和词数。不要给生成结果加 BOM、重排缩进或转换换行。目录与包来自同一仓库，摘要用于发现字节变化，选择来源时仍需核对仓库维护者。网络失败时可直接导入本地包。

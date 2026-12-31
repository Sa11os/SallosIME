# SallosIME 拼音词库

`pinyin.bin` 由 [build_lexicon.py](../tools/build_lexicon.py) 生成。Rust 在编译时通过 `include_bytes!` 嵌入只读数据，按拼写访问命中的桶。正常构建与运行均无需 Python、词库文件路径或网络连接。

## 数据来源

| 上游 | 使用内容 |
| --- | --- |
| [jieba 0.42.1](https://pypi.org/project/jieba/0.42.1/) | `jieba/dict.txt` 中的词与词频 |
| [pypinyin 0.55.0](https://pypi.org/project/pypinyin/0.55.0/) | `pinyin_dict.json` 中的单字读音和 `phrases_dict.json` 中的词语读音 |
| [pinyin-data](https://github.com/mozillazg/pinyin-data) 与 [phrase-pinyin-data](https://github.com/mozillazg/phrase-pinyin-data) | pypinyin 的字音与词音数据来源 |
| [local.tsv](local.tsv) | 项目专用词、日常短语、常用多音字与人工排序权重 |

第三方 MIT 声明见 [NOTICE.txt](NOTICE.txt)，发布时随安装包保留。修改词库来源时同步核实上游许可和署名。

## 数据范围与排序

当前快照含 20,925 个单字、138,954 个多字符词条（含品牌词），共 144,129 个拼写键、286,938 条候选记录。体积为 6,856,233 字节。

- 单字来自基本汉字区及〇。保留多音字，降低较少使用的副读音权重。结巴多字词选择词频至少为 4、长度至多 10 字的词。优先采用词语注音，缺少注音时按单字首音拼接。少量多音词仍可能需要人工补充。
- 每个拼写键最长 32 个字母，收录完整拼写与首字母简拼。高频词额外收录首音或末音缩成首字母的混拼。全拼候选全部保留，每个键另取最多 96 个高频简拼。单引号明确音节边界，`ü` 归一成 `v`。
- 候选代价以负对数词频为基础，附加简拼代价。按输入后缀动态规划组合长句，再对整句与前缀候选去重。排序后按每页 1–9 项分页，默认 5 项。选词后仅消耗对应拼写。基础词表保留固定词频。运行时另用音节索引加入个人词和已启用的扩展词，按确认次数、使用顺序和置顶状态调整代价。逐字模式可翻页选择低频单字。

`syllables.txt` 是单字读音规范化去重后的有序音节表，用于校验个人词及公开扩展词库。生成器同时更新仓库中的维护 Skill 音节表和许可副本。基础表不接收个人数据。扩展包另见[公开词库规范](../../../dictionaries/README.md)。

## 重建和检查

在项目根目录使用 Python 3.10 或更高版本的标准库运行生成脚本。默认从 PyPI 下载固定版本的两个归档，在内存中验证 SHA-256 后只读解析数据。也可以将 `jieba-0.42.1.tar.gz` 和 `pypinyin-0.55.0-py2.py3-none-any.whl` 放入同一文件夹，添加 `--source-dir <目录>` 离线重建。

```powershell
python crates/ime-core/tools/build_lexicon.py
cargo test --locked -p sallos-ime-core --test adaptive
python -X utf8 skills/sallos-ime-dictionaries/scripts/catalog.py --check
cargo run --locked -p sallos-ime-core --example adaptive_latency
cargo run --locked -p sallos-ime-core --example latency
```

`adaptive_latency` 使用合成大词库，`latency` 使用基础表。两者只统计合成字符串逐键调用核心的耗时，范围涵盖分词、排序和首屏候选生成。系统消息调度、窗口绘制和应用上屏需单独测量。

当前二进制 SHA-256 为 `3e1ce05b12bac1c9f360db18fa4f8f6f703420a7137e20f064e3560539af03a0`。更新词表后应同步本页规模、摘要以及 `pinyin.bin`。

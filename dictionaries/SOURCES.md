# 扩展词库来源

本页只覆盖公开示例包。[基础拼音词表](../crates/ime-core/data/README.md) 及生成校验器使用的音节表另有上游和许可。

| 词库 | 版本 | 条目 | 来源和筛选 |
| --- | --- | ---: | --- |
| robotics | 1.0.0 | 36 | 自行整理机械臂、运动学、控制、传感与标定的常用中文术语。按主题相关度赋权 |
| software | 1.0.0 | 36 | 自行整理软件开发、协作、编译、测试与发布术语。按开发场景常见程度赋权 |
| software | [1.1.0](packs/software-1.1.0.json) | 1,802 | 保留 1.0.0 的 36 条及其注音和权重，新增 1,766 条。重点补充 Rust、Java 和跨语言调用 |
| minecraft | [1.0.0](packs/minecraft-1.0.0.json) | 4,463 | 中文 Minecraft Wiki 贡献者、SallosIME。按 CC BY-NC-SA 3.0 提供，详见[逐页来源及改编说明](coverage/minecraft-1.0.0.md) |
| minecraft | [1.0.1](packs/minecraft-1.0.1.json) | 4,463 | [Java 版 26.4.1 与基岩版 26.71 分开记录](coverage/minecraft-1.0.1.md)，沿用 1.0.0 词条与 CC BY-NC-SA 3.0 许可 |
| wuthering-waves | [1.0.0](packs/wuthering-waves-1.0.0.json) | 4,730 | 鸣潮 BWIKI 贡献者、SallosIME。参考游戏 4.x / 4.0，按 CC BY-NC-SA 4.0 提供，详见[覆盖范围与版本索引](coverage/wuthering-waves-1.0.0.md) |

`robotics` 和 `software` 两套词库均由 SallosIME 独立选词和赋权，元数据标注 `original`，原创词库数据采用 [CC0-1.0](https://creativecommons.org/publicdomain/zero/1.0/)。没有使用个人输入资料、通讯录、项目内部词表或整表搬运的第三方语料。参考文档及基础词表沿用各自许可。

2026-12-30 整理时参考 [Rust 官方书的所有权章节](https://doc.rust-lang.org/book/ch04-00-understanding-ownership.html) 核对所有权和借用的语境，未复制原文或词表。手工标注中，执行器的“行”按 `xing`，测量的“量”按 `liang`，伺服的“伺”按 `si`，校准的“校”按 `jiao`，合并的“合”按 `he`，编译的“译”按 `yi`。录入只保留无声调拼音。

## 软件工程与编程 1.1.0 · 2026-12-30

本次按开发任务选词，优先收录可以直接用在报错说明、代码评审和技术文档里的中文术语。根据本地 Rust 工作区、桌面输入服务和 Java 虚拟机桥接的开发场景确定范围。未收录项目私有标识、路径或代码。以下资料于 2026-12-30 查阅，仅核对术语含义，未摘录原文或导入词表。

| 新增分组 | 条数 | 核对资料 |
| --- | ---: | --- |
| Rust 所有权、类型、宏和异步 | 264 | Rust 官方书的[引用与借用](https://doc.rust-lang.org/book/ch04-02-references-and-borrowing.html)、[生命周期](https://doc.rust-lang.org/book/ch10-03-lifetime-syntax.html)、[特征](https://doc.rust-lang.org/book/ch10-02-traits.html)、[共享状态](https://doc.rust-lang.org/book/ch16-03-shared-state.html)和 [Cargo 工作区](https://doc.rust-lang.org/cargo/reference/workspaces.html) |
| Rust 与 Java 互操作 | 51 | [Rust 外部函数声明](https://doc.rust-lang.org/reference/items/external-blocks.html)、[JNI 设计说明](https://docs.oracle.com/en/java/javase/21/docs/specs/jni/design.html) |
| Java 类型、虚拟机、集合、并发和框架 | 419 | [虚拟机规范第 5 章](https://docs.oracle.com/javase/specs/jvms/se21/html/jvms-5.html)、[线程池](https://docs.oracle.com/en/java/javase/21/docs/api/java.base/java/util/concurrent/ThreadPoolExecutor.html)、Spring 的[依赖注入](https://docs.spring.io/spring-framework/reference/core/beans/dependencies/factory-collaborators.html)与[声明式事务](https://docs.spring.io/spring-framework/reference/data-access/transaction/declarative/annotations.html)、[Maven 依赖机制](https://maven.apache.org/guides/introduction/introduction-to-dependency-mechanism.html) |
| 网络、数据库、桌面输入和工程实践等 | 1,032 | [Git 分支与合并](https://git-scm.com/book/zh/v2/Git-分支-分支的新建与合并)、[Windows 文本服务框架](https://learn.microsoft.com/zh-cn/windows/win32/tsf/text-services-framework)、[Electron 进程模型](https://www.electronjs.org/zh/docs/latest/tutorial/process-model) |

使用仓库[基础词表](../crates/ime-core/data/README.md)的单字读音辅助初注，按词义复核多音字。上游数据的 MIT 声明见 [NOTICE.txt](../crates/ime-core/data/NOTICE.txt)。方法重载和可重入锁的“重”读 `chong`，重量级锁读 `zhong`。调试和联调读 `tiao`，调度和调用读 `diao`。命令行和行锁读 `hang`，并行和执行读 `xing`。[校验](https://zdic.net/hans/校验)读 `jiao yan`，阻塞读 `zu se`，帧率读 `zhen lv`。

权重按开发场景设定，常用专业短语优先于有歧义的短词。同音的“编译器”保留 730，“编译期”设为 685。新版本 SHA-256 为 `7236aab49300ea2d208229a1761221673637f4d16ca66566fabfc063645bd36c`。

## Minecraft 我的世界 1.0.0 · 2026-12-30

参考中文 Minecraft Wiki 的 [Java 版数据值](https://zh.minecraft.wiki/w/Java版数据值)、[基岩版数据值](https://zh.minecraft.wiki/w/基岩版数据值)、[方块](https://zh.minecraft.wiki/w/方块)和[物品](https://zh.minecraft.wiki/w/物品)等页面。按[覆盖清单](coverage/minecraft-1.0.0.md)核对 7,161 行，归并为 3,097 个中文名称，再补充 1,366 条药水变种、玩家简称和常用短语。以“重生锚”与“重锤”区分 `chong` 和 `zhong`，核对“傀儡”读 `kui lei`。词库署名中文 Minecraft Wiki 贡献者、SallosIME，按 [CC BY-NC-SA 3.0](https://creativecommons.org/licenses/by-nc-sa/3.0/) 提供，仅限非商业使用。详见[分发声明](../crates/ime-core/data/NOTICE.txt)。

## Minecraft 我的世界 1.0.1 · 2026-12-30

分别对照官方 [Java 版 26.4](https://www.minecraft.net/en-us/article/minecraft-java-edition-26-4)、[26.4.1](https://www.minecraft.net/en-us/article/minecraft-java-edition-26-4-1) 和[基岩版 26.70](https://feedback.minecraft.net/hc/en-us/articles/50315932701837-Minecraft-Bedrock-Edition-26-70-Changelog)、[26.71](https://feedback.minecraft.net/hc/en-us/articles/51139845580557-Minecraft-Bedrock-Edition-26-71-Hotfix-Changelog) 的公告核对参考版本。两条更新线对应的中文 Wiki 修订号和抽查词分别存入 [Java 版记录](versions/minecraft/java/26.4.1.json)和[基岩版记录](versions/minecraft/bedrock/26.71.json)，由[词库版本索引](versions/minecraft/1.0.1.json)关联。此次仅调整版本信息、描述和标签，读音、权重、来源署名及许可沿用 1.0.0。

## 鸣潮 1.0.0 · 2026-12-30

游戏参考版本为 4.x 系列的 [4.0「归于暮乡的旧痂」](https://mc.kurogames.com/main/news/detail/6045)。从[鸣潮 BWIKI](https://wiki.biligame.com/wutheringwaves/首页)的公开条目标题和角色、成就页面选取专名，按[鸣潮 Wiki](https://yuanaruru.com/wuwa-wiki/zh-cn/)图鉴和[各版更新](https://yuanaruru.com/wuwa-wiki/zh-cn/versions/)核对名称与版本。整理技能和共鸣链、地名、任务、配队与养成用词，去重、转写、补词、注音并赋权。逐版新增项目、BWIKI 修订号和包摘要见[版本清单](versions/wuthering-waves/1.0.0.json)。

使用[基础拼音词表](../crates/ime-core/data/README.md)辅助初注。漂泊者读 `piao bo zhe`，长离读 `chang li`，[仇远](https://wutheringwaves.wiki.gg/wiki/Qiuyuan)读 `qiu yuan`，[卜灵](https://wutheringwaves.wiki.gg/wiki/Buling)读 `bu ling`。岁主「角」用 `jue`，重击用 `zhong`，重奏用 `chong`。同音时优先「残象」和「武器」，其次为「残响」和「雾气」。通用短词、故事标题与单字降低权重。

本扩展词库署名鸣潮 BWIKI 贡献者、SallosIME，按 [CC BY-NC-SA 4.0](https://creativecommons.org/licenses/by-nc-sa/4.0/deed.zh-hans) 提供，仅限非商业使用，改编时须保留署名并采用相同许可。详见[分发声明](../crates/ime-core/data/NOTICE.txt)。

后续维护请追加词库 ID、版本、选词范围、来源链接、核对日期、许可和读音说明。无法确认再分发条件的整表暂不纳入。

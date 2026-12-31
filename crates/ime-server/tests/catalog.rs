use anyhow::Result;
use sallos_ime_core::personal::Index;
use sallos_ime_core::session::{Action, Session};
use sallos_ime_server::catalog::{Catalog, Pack};
use sallos_ime_server::profile::{Change, Data};
use std::path::Path;

fn first_page(index: &Index, code: &str) -> Vec<String> {
    let mut session = Session::default();
    for c in code.chars() {
        session.apply_with(Action::Type(c), index);
    }
    session.input.candidates().to_vec()
}

#[test]
fn wuthering_waves_tracks_game_versions_and_suggests_terms() -> Result<()> {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../dictionaries");
    let catalog = Catalog::parse(&std::fs::read(root.join("index.json"))?)?;
    let listing = catalog
        .dictionaries
        .iter()
        .find(|item| item.meta.id == "wuthering-waves")
        .unwrap();
    let meta = &listing.meta;
    let pack = listing.verify(&std::fs::read(root.join(listing.path()))?)?;
    let path = root
        .join("versions")
        .join(&meta.id)
        .join(format!("{}.json", meta.version));
    let record: serde_json::Value = serde_json::from_slice(&std::fs::read(path)?)?;
    assert_eq!(record["id"], meta.id);
    assert_eq!(record["dictionary_version"], meta.version);
    assert_eq!(record["entry_count"], listing.count);
    assert_eq!(record["sha256"], listing.sha256);
    let game = record["game_version"].as_str().unwrap();
    let series = format!("{}.x", game.split_once('.').unwrap().0);
    assert_eq!(record["game_series"], series);
    assert!(meta.tags.contains(&series) && meta.tags.iter().any(|t| t == game));
    assert!(meta.matches(&format!("鸣潮 WuWa {series} {game}")));
    let releases = record["releases"].as_object().unwrap();
    assert!(
        meta.description
            .contains(releases[game]["name"].as_str().unwrap())
    );
    let words: std::collections::HashSet<_> =
        pack.entries.iter().map(|e| e.text.as_str()).collect();
    for (version, release) in releases {
        for key in [
            "resonators",
            "weapons",
            "echoes",
            "sonatas",
            "regions",
            "quests",
        ] {
            for term in release[key].as_array().unwrap() {
                assert!(
                    words.contains(term.as_str().unwrap()),
                    "{version} {key} {term}"
                );
            }
        }
    }

    let switch = |on| Change::Enable(meta.id.clone(), on);
    let installed = Data::default().changed(Change::Install(pack))?;
    let enabled = installed.changed(switch(true))?;
    let active = enabled.index();
    let before = installed.index();
    let disabled = enabled.changed(switch(false))?.index();
    for (code, word) in [
        ("piaobozhe", "漂泊者"),
        ("gongmingjiefang", "共鸣解放"),
        ("gmjf", "共鸣解放"),
        ("gongmingjf", "共鸣解放"),
        ("qiuyuan", "仇远"),
        ("changli", "长离"),
        ("buling", "卜灵"),
        ("luxier", "露希尔"),
        ("bufaluoshanmai", "布法罗山脉"),
        ("jinxi", "今汐"),
        ("shenghai", "声骸"),
    ] {
        assert!(
            first_page(&active, code).iter().any(|s| s == word),
            "{word}"
        );
        assert_eq!(first_page(&disabled, code), first_page(&before, code));
    }
    assert_eq!(&first_page(&active, "canxiang")[..2], ["残象", "残响"]);
    Ok(())
}

#[test]
fn minecraft_tracks_java_and_bedrock_releases_independently() -> Result<()> {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../dictionaries");
    let catalog = Catalog::parse(&std::fs::read(root.join("index.json"))?)?;
    let listing = catalog
        .dictionaries
        .iter()
        .find(|item| item.meta.id == "minecraft")
        .unwrap();
    let meta = &listing.meta;
    let pack = listing.verify(&std::fs::read(root.join(listing.path()))?)?;
    let versions = root.join("versions").join(&meta.id);
    let read =
        |path| -> Result<serde_json::Value> { Ok(serde_json::from_slice(&std::fs::read(path)?)?) };
    let record = read(versions.join(format!("{}.json", meta.version)))?;
    assert_eq!(record["id"], meta.id);
    assert_eq!(record["dictionary_version"], meta.version);
    assert_eq!(record["entry_count"], listing.count);
    assert_eq!(record["sha256"], listing.sha256);
    let words: std::collections::HashSet<_> =
        pack.entries.iter().map(|e| e.text.as_str()).collect();
    for (edition, label) in [("java", "Java 版"), ("bedrock", "基岩版")] {
        let version = record["editions"][edition].as_str().unwrap();
        let game = read(versions.join(edition).join(format!("{version}.json")))?;
        assert_eq!(game["edition"], edition);
        assert_eq!(game["game_version"], version);
        let series = game["game_series"].as_str().unwrap();
        assert!(version.starts_with(series.strip_suffix('x').unwrap()));
        assert!(meta.description.contains(&format!("{label} {version}")));
        assert!(meta.matches(&format!("MC {edition} {series} {version}")));
        for key in ["content_examples", "edition_examples"] {
            let examples = game[key].as_array().unwrap();
            assert!(!examples.is_empty());
            for term in examples {
                assert!(words.contains(term.as_str().unwrap()), "{edition} {term}");
            }
        }
    }
    Ok(())
}

#[test]
fn minecraft_pack_matches_both_editions_and_respects_switch() -> Result<()> {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../dictionaries");
    let catalog = Catalog::parse(&std::fs::read(root.join("index.json"))?)?;
    let listing = catalog
        .dictionaries
        .iter()
        .find(|item| item.meta.id == "minecraft")
        .unwrap();
    assert!(listing.meta.matches("MC 我的世界 Java版 基岩版"));
    let pack = listing.verify(&std::fs::read(root.join(listing.path()))?)?;
    let old = Pack::parse(&std::fs::read(root.join("packs/minecraft-1.0.0.json"))?)?;
    let installed = Data::default().changed(Change::Install(old))?;
    let switch = |on| Change::Enable("minecraft".into(), on);
    let enabled = installed
        .changed(switch(true))?
        .changed(Change::Install(pack))?;
    assert!(enabled.library.packs[0].enabled);
    let active = enabled.index();
    let before = installed.index();
    let disabled = enabled.changed(switch(false))?.index();
    for (code, word) in [
        ("wodeshijie", "我的世界"),
        ("hongshizhongjiqi", "红石中继器"),
        ("hszjq", "红石中继器"),
        ("hongshizjq", "红石中继器"),
        ("tiekuilei", "铁傀儡"),
        ("moyingzz", "末影珍珠"),
        ("chongshengmao", "重生锚"),
        ("zhongchui", "重锤"),
        ("lvbaoshi", "绿宝石"),
        ("shilianmishi", "试炼密室"),
        ("diaoling", "凋灵"),
        ("bingfengdongxue", "冰封洞穴"),
        ("tiaoshibang", "调试棒"),
        ("xingweibao", "行为包"),
    ] {
        assert!(
            first_page(&active, code).iter().any(|s| s == word),
            "{word}"
        );
        assert_eq!(first_page(&disabled, code), first_page(&before, code));
    }
    assert_eq!(&first_page(&active, "diaoling")[..2], ["凋灵", "凋零"]);
    Ok(())
}

#[test]
fn software_upgrade_keeps_switch_and_suggests_rust_and_java_terms() -> Result<()> {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../dictionaries");
    let catalog = Catalog::parse(&std::fs::read(root.join("index.json"))?)?;
    let listing = catalog
        .dictionaries
        .iter()
        .find(|item| item.meta.id == "software")
        .unwrap();
    assert!(listing.meta.matches("Rust Java"));
    let old = Pack::parse(&std::fs::read(root.join("packs/software-1.0.0.json"))?)?;
    let new = listing.verify(&std::fs::read(root.join(listing.path()))?)?;
    let switch = |on| Change::Enable("software".into(), on);
    let installed = Data::default().changed(Change::Install(old))?;
    let enabled = installed
        .changed(switch(true))?
        .changed(Change::Install(new))?;
    let before = installed.index();
    let active = enabled.index();
    let disabled = enabled.changed(switch(false))?.index();
    for (stem, word) in [
        ("suoyouquanzhuanyi", "所有权转移"),
        ("syqzy", "所有权转移"),
        ("suoyouqzy", "所有权转移"),
        ("shuangqinweipaijizhi", "双亲委派机制"),
        ("sqwpjz", "双亲委派机制"),
        ("shuangqinwpjz", "双亲委派机制"),
        ("fangfachongzai", "方法重载"),
        ("kchongrs", "可重入锁"),
    ] {
        let page = first_page(&active, stem);
        assert!(page.iter().any(|item| item == word), "{word}");
        assert_eq!(first_page(&disabled, stem), first_page(&before, stem));
    }
    let page = first_page(&active, "bianyiqi");
    assert_eq!(&page[..2], ["编译器", "编译期"]);
    Ok(())
}

#[test]
fn public_catalog_validates_and_roundtrips() -> Result<()> {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../dictionaries");
    let catalog = Catalog::parse(&std::fs::read(root.join("index.json"))?)?;
    assert!(!catalog.dictionaries.is_empty());
    let mut data = Data::default();
    for listing in catalog.dictionaries {
        assert!(listing.meta.matches(&format!(
            "{} {}",
            listing.meta.id.to_uppercase(),
            listing.meta.title
        )));
        assert!(!listing.meta.matches("no-match-synthetic-000"));
        let bytes = std::fs::read(root.join(listing.path()))?;
        let mut pack = listing.verify(&bytes)?;
        assert!(listing.verify(&bytes[1..]).is_err());
        assert!(Pack::parse(&serde_json::to_vec(&pack)?)? == pack);
        data = data.changed(Change::Install(pack.clone()))?;
        assert!(!data.library.packs.last().unwrap().enabled);
        data = data.changed(Change::Enable(listing.meta.id.clone(), true))?;
        assert!(data.changed(Change::Install(pack.clone())).is_err());
        let mut newer = pack.clone();
        let version = semver::Version::parse(&pack.meta.version)?;
        newer.meta.version = format!("{}.{}.{}", version.major, version.minor, version.patch + 1);
        let upgraded = data.changed(Change::Install(newer))?;
        assert!(upgraded.library.packs.last().unwrap().enabled);
        assert!(upgraded.changed(Change::Install(pack.clone())).is_err());
        pack.entries.push(pack.entries[0].clone());
        assert!(pack.validate().is_err());
        pack.entries.pop();
        pack.meta.id = "../path".into();
        assert!(pack.validate().is_err());
    }
    assert!(data.library.packs.iter().all(|p| p.enabled));
    let backup = serde_json::to_vec(&data.library)?;
    assert!(data.changed(Change::ReplaceLibrary(serde_json::from_slice(&backup)?))? == data);
    Ok(())
}

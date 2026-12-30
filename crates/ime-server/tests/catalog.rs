use anyhow::Result;
use sallos_ime_server::catalog::{Catalog, Pack};
use sallos_ime_server::profile::{Change, Data};
use std::path::Path;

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

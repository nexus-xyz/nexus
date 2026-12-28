use super::*;
use crate::pdf::tests::pdf_built;
use crate::pdf_engine::{Done, Engine};
use std::time::Duration;

fn fixture() -> (CacheKey, Vec<Arc<PageIndex>>) {
    let bytes = pdf_built(3, "BT /F1 12 Tf 72 720 Td (Loss function) Tj ET", "", "");
    let key = CacheKey::new(&bytes, SystemTime::UNIX_EPOCH);
    let (mut engine, _, mut answers) = Engine::open(Arc::new(bytes)).unwrap();
    engine.index(0);
    let mut pages = vec![None; 3];
    for _ in 0..3 {
        let Some(Done::Indexed(page, index)) = futures::executor::block_on(futures::StreamExt::next(&mut answers))
        else {
            panic!("expected a page index");
        };
        pages[page] = Some(index);
    }
    (key, pages.into_iter().map(Option::unwrap).collect())
}

#[test]
fn three_pages_keep_their_text_leads_and_glyph_ranges() {
    let root = tempfile::tempdir().unwrap();
    let cache = Cache::at(root.path().into());
    let (key, pages) = fixture();
    cache.store_index(key, &pages).unwrap();
    assert!(cache.load_index(key, 2).is_none());
    let loaded = cache.load_index(key, 3).unwrap();
    assert_eq!(loaded.len(), pages.len());
    for (before, after) in pages.iter().zip(loaded) {
        assert_eq!(before.folded(), "loss function");
        assert_eq!(before.folded(), after.folded());
        assert_eq!(before.lead(), after.lead());
        for i in 0..before.folded().len() {
            assert_eq!(before.glyphs_in(i..i + 1), after.glyphs_in(i..i + 1));
        }
    }
    let dir = cache.directory(key);
    fs::write(dir.join("meta.json"), br#"{"version":0,"pages":3}"#).unwrap();
    assert!(cache.load_index(key, 3).is_none());
}

#[test]
fn changed_size_time_or_sample_misses() {
    let root = tempfile::tempdir().unwrap();
    let cache = Cache::at(root.path().into());
    let time = SystemTime::UNIX_EPOCH;
    let bytes = pdf_built(1, "", "", "");
    cache
        .store_index(CacheKey::new(&bytes, time), &[Arc::default()])
        .unwrap();
    assert!(
        cache
            .load_index(CacheKey::new(&bytes, time + Duration::from_secs(1)), 1)
            .is_none()
    );
    let mut changed = bytes;
    changed.push(b' ');
    assert!(cache.load_index(CacheKey::new(&changed, time), 1).is_none());
    changed.remove(0);
    assert!(cache.load_index(CacheKey::new(&changed, time), 1).is_none());
}

#[test]
fn short_or_damaged_index_is_removed() {
    let root = tempfile::tempdir().unwrap();
    let cache = Cache::at(root.path().into());
    let (key, pages) = fixture();
    let path = cache.directory(key).join("index.bin");
    for truncate in [true, false] {
        cache.store_index(key, &pages).unwrap();
        let mut bytes = fs::read(&path).unwrap();
        if truncate {
            bytes.pop();
        } else {
            bytes[2] ^= 1;
        }
        fs::write(&path, bytes).unwrap();
        assert!(cache.load_index(key, 3).is_none());
        assert!(!path.exists());
    }
}

#[test]
fn a_hit_protects_an_older_entry_when_the_next_write_exceeds_the_cap() {
    let root = tempfile::tempdir().unwrap();
    let mut cache = Cache::at(root.path().into());
    let keys = [1, 2, 3].map(|n| CacheKey { id: [n; 32] });
    let pages = [Arc::default()];
    for key in &keys[..2] {
        cache.store_index(*key, &pages).unwrap();
        File::open(cache.directory(*key))
            .unwrap()
            .set_modified(SystemTime::UNIX_EPOCH + Duration::from_secs(key.id[0] as u64))
            .unwrap();
    }
    let dir = cache.directory(keys[0]);
    cache.cap =
        2 * (fs::metadata(dir.join("index.bin")).unwrap().len() + fs::metadata(dir.join("meta.json")).unwrap().len());
    cache.load_index(keys[0], 1).unwrap();
    cache.store_index(keys[2], &pages).unwrap();
    assert!(!cache.directory(keys[1]).exists());
    for key in [keys[0], keys[2]] {
        cache.load_index(key, 1).unwrap();
    }
}

#[test]
fn preview_keeps_only_the_last_page_and_checks_pixel_length() {
    let root = tempfile::tempdir().unwrap();
    let cache = Cache::at(root.path().into());
    let key = CacheKey { id: [1; 32] };
    let mut preview = Preview {
        page: 0,
        pages: 3,
        points: (612., 792.),
        bucket: 2,
        theme: Theme::Sepia,
        width: 2,
        height: 1,
    };
    cache.store_preview(key, &preview, &[1; 8]).unwrap();
    preview.page = 2;
    cache.store_preview(key, &preview, &[2; 8]).unwrap();
    assert!(cache.store_preview(key, &preview, &[3; 7]).is_none());
    assert!(cache.load_preview(key, 0).is_none());
    assert_eq!(cache.load_preview(key, 2), Some((preview, vec![2; 8])));
    let path = cache.directory(key).join("preview.raw");
    fs::write(&path, b"short").unwrap();
    assert!(cache.load_preview(key, 2).is_none());
    assert!(!path.exists());
}

#[test]
fn trailer_identity_uses_the_first_id_and_still_checks_size_and_time() {
    let time = SystemTime::UNIX_EPOCH;
    let key = |first: &str, second: &str, extra: &str, modified| {
        let trailer = format!("/ID [<{first}> <{second}>]{extra}");
        CacheKey::new(&crate::pdf::tests::pdf_described(&[""], "", &trailer), modified)
    };
    let a = "0123456789abcdef";
    let b = "fedcba9876543210";
    let original = key(a, a, "", time);
    assert_eq!(original, key(a, b, "", time));
    assert_ne!(original, key(b, a, "", time));
    assert_ne!(original, key(a, a, " ", time));
    assert_ne!(original, key(a, a, "", time + Duration::from_millis(1)));
}

//! Free Orbs cells only, local review. A catalog of non-image projection
//! signs, never samples from a player's stash. Old provider IDs (e.g.
//! crimson-leather) describe neither the visible art nor the current name.
//! Never use a slot number, stack count or a price as an identity hint.
use crate::{fingerprints::masked_stack, ritual_model::Rect, scan::Shot};
use serde_json::Value;

struct Ref {
    name: &'static str,
    id: &'static str,
    details: &'static str,
    category: &'static str,
    hash: [u64; 8],
}
impl Ref {
    fn feed(&self) -> &'static str {
        if self.category == "Forgemarks" {
            "Forgemarks"
        } else {
            "Currency"
        }
    }
}

// Calculated locally from poe.ninja's English item references. Only
// projection signs and exact, public metadata are retained in the build.
#[rustfmt::skip]
const REFS: &[Ref] = &[
    Ref { name: "Architect's Orb", id: "architects-orb", details: "architects-orb", category: "Vaal",
        hash: [0xbdc3d088fe8d354e, 0x1fb45f84dc106f4a, 0x06f19f068124cbb8, 0x7c3cafd54b915e02, 0xfa62a97c77548d31, 0xc173a30a55b6c624, 0x0ab880b21012650c, 0xab62e1920bad0728] },
    Ref { name: "Auric Gold", id: "auric-gold", details: "auric-gold", category: "Forgemarks",
        hash: [0x791b010ae71cbcce, 0x6f66c4fdcd425963, 0xfe2b998fd03bce5b, 0x71bc689589df488a, 0x6b7bbdd6ef2aba28, 0x95531481c69e0e21, 0x8c2149a13d3fbe0d, 0xae6b51009b7d86ac] },
    Ref { name: "Bloodvial of Eldra", id: "bloodvial-of-eldra", details: "bloodvial-of-eldra", category: "Forgemarks",
        hash: [0x3b0b3173060cf0ec, 0x6638724cdc09d5f2, 0x6e8188ab8d10c5f3, 0xd010c6fe62422c8b, 0xef643c3cdfe8a1f0, 0xdd024ec88dcafae1, 0xab8969a5411e0255, 0xa862ab041fbc1f3a] },
    Ref { name: "Bloodvial of Komaki", id: "bloodvial-of-komaki", details: "bloodvial-of-komaki", category: "Forgemarks",
        hash: [0x2d9f37725518f47c, 0x443ce3ac8db8c5d6, 0x4c9896ffd091cd3b, 0xa01c52fe7664a821, 0xeb6e24bdbf8ce7e6, 0x8c244bf047c3b2cd, 0xab19e83106170245, 0xe947ac0a0c999a32] },
    Ref { name: "Bloodvial of Rithva", id: "bloodvial-of-rithva", details: "bloodvial-of-rithva", category: "Forgemarks",
        hash: [0x8bcfb187452dd4fc, 0x4c39178c8f48d4d6, 0x6918d3bbd091cdbb, 0x802c45fe24c62018, 0xeaae34bd5f88e377, 0xb9070ed80ee214ff, 0x8b55ee3310040067, 0x890ead3b4e895231] },
    Ref { name: "Bloodvial of Sevira", id: "bloodvial-of-sevira", details: "bloodvial-of-sevira", category: "Forgemarks",
        hash: [0xbaddf95e2030597e, 0x465ef18f060cde77, 0x734a93db16af360d, 0x0929b3ee2021c1d9, 0x7b2f3ddc6cecfae3, 0xf00789853c323fbb, 0x8a9ffe219113e297, 0x992b1d2a488801f1] },
    Ref { name: "Crimson Iron", id: "crimson-iron", details: "crimson-iron", category: "Forgemarks",
        hash: [0x3843c52fcb0c878d, 0x4762f4b59c2bf773, 0xc12aa924c4959b0d, 0xf33e2a7d90267c05, 0x0bba3d3f2f2ca920, 0x99233e4097426cf5, 0xaf2c7ba01d147814, 0xcfceb0d083ddd72a] },
    Ref { name: "Eternal Gold", id: "eternal-gold", details: "eternal-gold", category: "Forgemarks",
        hash: [0x1913088ad62d429c, 0x0b14600b15dc40b2, 0x873bb202da0ff17d, 0x73ae799ca8ed5652, 0x2e3e09dc6746fb28, 0xa6571c30439e8143, 0x0530e1a60974a068, 0x8a4dace022bd23c4] },
    Ref { name: "Incurable Hide", id: "incurable-hide", details: "incurable-hide", category: "Forgemarks",
        hash: [0x6dd4a34af32cd30e, 0x0611c28ebe14df62, 0xdc77398f32558119, 0x6dba1b9639740888, 0x6bba9dfd1c246e60, 0x924719b0275e06df, 0x855fd4b11314119d, 0x998bcaa2fad57667] },
    Ref { name: "Raw Bloodstone", id: "raw-bloodstone", details: "raw-bloodstone", category: "Forgemarks",
        hash: [0xbb578b5cfa69149b, 0x271c4b04dd1e1b83, 0xe8bdf09312848b09, 0x72189eb574755094, 0xaebecd5dbb587f42, 0xe0356b30579f07d2, 0x381ade303134ee95, 0xa99b74b267a47626] },
    Ref { name: "Sanguar Oil", id: "crimson-silver", details: "sanguar-oil", category: "Forgemarks",
        hash: [0x3146a160c3eee483, 0x0a960b2dde4f75f6, 0xc31ca7cdddc8c319, 0xa2006a173de6f685, 0x4b7a59551b422b20, 0xdc5b36985385a1c4, 0xba1821f5553a62ad, 0xfb2ba542e398644d] },
    Ref { name: "Sanguar Resin", id: "crimson-copper", details: "sanguar-resin", category: "Forgemarks",
        hash: [0xa345530958d5b733, 0xdee24465cf5310fd, 0xf4d420fc1227d8a8, 0xafa0e46f10e1cac4, 0x61bff5f3486a6e70, 0xdc5b25b00f734ac7, 0x865c37c5163ea1ec, 0x0ecc737326c8204c] },
    Ref { name: "Sanguar Thread", id: "crimson-leather", details: "sanguar-thread", category: "Forgemarks",
        hash: [0x89c3d98afe0831df, 0x537a6f800d18cd8e, 0xc4d795af12b8c33d, 0xecb6b2f760f3d094, 0xfe3a51b853d93b62, 0xff27092c019bceeb, 0x8d5961b4333e6ffb, 0x8b03a6f3618c93ac] },
    Ref { name: "Sanguine Iron", id: "sanguine-iron", details: "sanguine-iron", category: "Forgemarks",
        hash: [0xb94340aeee0c04de, 0x1a74f6da0a4fd5f6, 0xedbcb02bd2058d5f, 0xbf2c6f7b2de7d853, 0x4afeb1e4f7843f20, 0xb10327c807d2226b, 0x2d1cd7b4313f61a5, 0x894e0912a27d76a5] },
    Ref { name: "Scarlet Hide", id: "scarlet-hide", details: "scarlet-hide", category: "Forgemarks",
        hash: [0xa957883f7b1a22df, 0x563660addc1917a6, 0xffc1a3af903d6e3d, 0x6f90a7ff91ebcd1d, 0x0a39b8ec7b043970, 0xd9418e800ae8624b, 0x0d38eaf01115ef04, 0xe862f162108e17a4] },
    Ref { name: "Sovereign Iron", id: "sovereign-iron", details: "sovereign-iron", category: "Forgemarks",
        hash: [0xb9cfc7a8e24e184c, 0x0507e93e8618d5c2, 0xa700f037d2d4a91d, 0x363e6bffb9e4440b, 0x7bfb9dfc7f347f6b, 0x9363395a87f62773, 0x2429c1a301566441, 0x9b1e984092ad1686] },
    Ref { name: "Undying Hide", id: "undying-hide", details: "undying-hide", category: "Forgemarks",
        hash: [0xef0d088bc729264e, 0x0e24362f8f435133, 0xef9cb9e7900dd801, 0x1b1a669d8d61ec49, 0x0b3b21ecff847d31, 0x9567390bc4d726fb, 0xae6947a5b0164065, 0xbf6a50a83abd16a1] },
    Ref { name: "Vaal Orb", id: "vaal", details: "vaal-orb", category: "Currency",
        hash: [0xd199029bc04f9d4e, 0x16037d5062c6de60, 0x364acae3c51e5efc, 0x7772570ca8ed5488, 0xf6383d8a5d09a9a1, 0xbfaf914a66bc5577, 0x38a58dad098af23b, 0xbded7d815be403e0] },
    Ref { name: "Vermilion Gold", id: "vermilion-gold", details: "vermilion-gold", category: "Forgemarks",
        hash: [0xb943450dc20da54e, 0x43564b964a0969f3, 0x2698d216c1078bbd, 0x72944dff11f76510, 0xab1a0cbf771abd68, 0xe2773f9496860443, 0x0c38e1a4193eaec5, 0xb96a5692010c32ac] },
];

fn entry(name: &str) -> Option<&'static Ref> {
    REFS.iter()
        .find(|r| r.name.eq_ignore_ascii_case(name.trim()))
}

// Match each named Verisium commodity to its provider ID even if the
// general index has a stale quote under a similarly named currency.
const VERISIUM: &[(&str, &str)] = &[
    ("Adaptive Alloy", "adaptive-alloy"),
    ("Celestial Alloy", "celestial-alloy"),
    ("Cyclonic Alloy", "cyclonic-alloy"),
    ("Exceptional Verisium", "exceptional-verisium"),
    ("Expansive Alloy", "expansive-alloy"),
    ("Liquid Verisium", "liquid-verisium"),
    ("Medved's Crest of the Circle", "medveds-crest-of-the-circle"),
    ("Mystic Alloy", "mystic-alloy"),
    ("Olroth's Crest of the Sun", "olroths-crest-of-the-sun"),
    ("Prismatic Alloy", "prismatic-alloy"),
    ("Protective Alloy", "protective-alloy"),
    ("Revered Starlit Ore", "revered-starlit-ore"),
    ("Runic Alloy", "runic-alloy"),
    ("Sovereign Alloy", "sovereign-alloy"),
    ("Swift Alloy", "swift-alloy"),
    ("The Runebinder's Alloy", "the-runebinders-alloy"),
    ("The Runefather's Alloy", "the-runefathers-alloy"),
    ("Transcendent Alloy", "transcendent-alloy"),
    ("Uhtred's Crest of the Chalice", "uhtreds-crest-of-the-chalice"),
    ("Venerable Starlit Ore", "venerable-starlit-ore"),
    ("Veridical Starlit Ore", "veridical-starlit-ore"),
    ("Verisium", "verisium"),
    ("Vorana's Crest of the Scythe", "voranas-crest-of-the-scythe"),
    ("Warding Starlit Ore", "warding-starlit-ore"),
];

fn metal(name: &str) -> Option<(&'static str, &'static str)> {
    VERISIUM.iter().copied().find(|(n,_)| n.eq_ignore_ascii_case(name.trim()))
}

pub fn feed(name: &str) -> Option<&'static str> {
    entry(name).map(Ref::feed).or_else(|| metal(name).map(|_| "Verisium"))
}

fn plain(row: &Value) -> bool {
    row["variant"].is_null() || row["variant"].as_str().is_some_and(|v| v.trim().is_empty())
}

// Reject a reused internal ID, multiple lines, an explicit variant or
// a name collision, even when the generic exchange parser found a price.
pub fn valid_quote(doc: &Value, source: &str, name: &str) -> bool {
    let (expected, id, details, category) = if let Some(r) = entry(name) {
        (r.name, r.id, r.details, r.category)
    } else if let Some((n, id)) = metal(name) {
        (n, id, id, "Verisium")
    } else {
        return true;
    };
    if Some(source) != feed(name) || name != expected {
        return false;
    }
    let (Some(items), Some(lines)) = (doc["items"].as_array(), doc["lines"].as_array()) else {
        return false;
    };
    let mut metadata = items.iter().filter(|i| {
        i["id"] == id
            || i["detailsId"] == details
            || i["name"]
                .as_str()
                .is_some_and(|s| s.trim().eq_ignore_ascii_case(name))
    });
    let Some(item) = metadata.next() else {
        return false;
    };
    let mut values = lines.iter().filter(|i| i["id"] == id);
    metadata.next().is_none()
        && item["id"] == id
        && item["name"] == name
        && item["detailsId"] == details
        && item["category"] == category
        && plain(item)
        && values.next().is_some_and(plain)
        && values.next().is_none()
}

fn rank(hash: [u64; 8]) -> (u32, u32, &'static str) {
    let (mut first, mut second, mut name) = (513, 513, "");
    for r in REFS {
        let cost = hash
            .iter()
            .zip(r.hash)
            .map(|(&a, b)| (a ^ b).count_ones())
            .sum::<u32>();
        if cost < first {
            (second, first, name) = (first, cost, r.name);
        } else {
            second = second.min(cost);
        }
    }
    (first, second - first, name)
}

fn consensus(votes: impl Iterator<Item = (u32, u32, &'static str)>) -> Option<&'static str> {
    let (mut winner, mut strong, mut count) = (None, false, 0);
    for (cost, gap, name) in votes {
        if cost > 120 || gap < 45 {
            continue;
        }
        if winner.is_some_and(|w| w != name) {
            return None;
        }
        winner = Some(name);
        strong |= cost <= 92 && gap >= 62;
        count += 1;
    }
    winner.filter(|_| strong && count >= 2)
}

pub fn identify(s: &Shot, r: Rect) -> Option<&'static str> {
    if r.w < 40
        || r.h < 40
        || r.w.abs_diff(r.h) > 2
        || r.x < 0
        || r.y < 0
        || r.x + r.w > s.width as i32
        || r.y + r.h > s.height as i32
    {
        return None;
    }
    let step = ((r.w + 35) / 70).max(1);
    let offsets = [
        (0, 0),
        (-1, 0),
        (1, 0),
        (0, -1),
        (0, 1),
        (-1, 1),
        (1, 1),
        (-1, -1),
        (1, -1),
    ];
    consensus(offsets.into_iter().filter_map(|(dx, dy)| {
        let rect = Rect {
            x: r.x + dx * step,
            y: r.y + dy * step,
            ..r
        };
        if rect.x < 0
            || rect.y < 0
            || rect.x + r.w > s.width as i32
            || rect.y + r.h > s.height as i32
        {
            return None;
        }
        Some(rank(masked_stack(s, rect)))
    }))
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    #[test]
    fn ties_outliers_and_disagreement_abstain() {
        let hit = (62, 89, "Crimson Iron");
        assert_eq!(consensus([hit, hit].into_iter()), Some("Crimson Iron"));
        for alt in [
            (52, 0, "Vermilion Gold"),
            (121, 80, "Crimson Iron"),
            (71, 94, "Sanguine Iron"),
        ] {
            assert_eq!(consensus([hit, alt].into_iter()), None);
        }
        assert_eq!(consensus([(102, 85, "Crimson Iron"); 9].into_iter()), None);
        for r in REFS {
            let (d, gap, n) = rank(r.hash);
            assert!(d == 0 && gap >= 62 && n == r.name);
        }
    }
    #[test]
    fn current_identity_required_even_when_id_survives_a_rename() {
        let doc = json!({"items":[{"id":"crimson-leather","name":"Sanguar Thread","detailsId":"sanguar-thread","category":"Forgemarks"}],"lines":[{"id":"crimson-leather","primaryValue":2}]});
        let good = |d: &Value| valid_quote(d, "Forgemarks", "Sanguar Thread");
        assert!(good(&doc));
        assert!(!valid_quote(&doc, "Currency", "Sanguar Thread"));
        for which in ["items", "lines"] {
            let mut d = doc.clone();
            d[which][0]["variant"] = json!("Greater");
            assert!(!good(&d));
            let mut d = doc.clone();
            let duplicate = d[which][0].clone();
            d[which].as_array_mut().unwrap().push(duplicate);
            assert!(!good(&d));
        }
        for field in ["id", "category", "detailsId", "name"] {
            let mut d = doc.clone();
            d["items"][0][field] = json!("Crimson Leather");
            assert!(!good(&d));
        }
    }
}

#[test]
fn metals_require_the_exact_provider_and_unambiguous_id() {
    for &(name, id) in VERISIUM {
        let mut d = serde_json::json!({"items":[{"name":name,"id":id,"detailsId":id,"category":"Verisium"}],
            "lines":[{"id":id}]});
        assert!(valid_quote(&d,"Verisium",name));
        assert!(!valid_quote(&d,"Currency",name));
        d["items"][0]["variant"] = "exceptional".into();
        assert!(!valid_quote(&d,"Verisium",name));
        d["items"][0]["variant"] = Value::Null;
        d["lines"].as_array_mut().unwrap().push(serde_json::json!({"id":id}));
        assert!(!valid_quote(&d,"Verisium",name));
    }
}

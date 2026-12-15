//! Public Evaluate examples rebuilt from synthetic English clipboard records.
//! Marketplace rows below are fixture data, never listings returned by GGG.
#![allow(unsafe_op_in_unsafe_fn)]
use super::*;

const SABLE_LIVE_REGRESSION:&str = "Item Class: Two Hand Swords\nRarity: Unique\nSable Edge\nCovetous Blade\n--------\nQuality: +20% (augmented)\nPhysical Damage: 320-485\nCritical Hit Chance: 5.00%\nAttacks per Second: 1.25\n--------\nSockets: S S\n--------\nItem Level: 82\n--------\n36% increased Physical Damage (rune)\n--------\nLeeches 18.57(15.00-20.00)% of Physical Damage as Life (implicit)\n--------\n268(250-350)% increased Physical Damage\n+3(1-3) to Level of all Melee Skills\n+27(21-30) to Strength and Dexterity\nBleeding you inflict deals damage 100% faster\n25% increased Attack Speed while Leeching\n--------\nModifiable";
impl App {
    pub(super) unsafe fn unmapped_regression(&mut self)->anyhow::Result<()> {
        use anyhow::{ensure,Context};
        let raw="Item Class: Two Hand Swords\nRarity: Rare\nDuplicate Example\nCovetous Blade\n--------\nPhysical Damage: 320-485\nCritical Hit Chance: 5.00%\nAttacks per Second: 1.25\n--------\nItem Level: 82\n--------\n201% increased Physical Damage\n271% increased Physical Damage\n+3 to Level of all Melee Skills\nAttacks Gain Fictional Modifier While Testing";
        self.item_view(market::item(raw).map_err(anyhow::Error::msg)?,raw);
        self.command(price_view::CLEAR_ITEM_FILTERS,0);
        for needle in ["201% increased Physical Damage","271% increased Physical Damage","Attacks Gain Fictional Modifier"] {
            let i=self.tooltip.iter().position(|r|r.index.is_none() && r.text.contains(needle)&&r.text.ends_with(" · Not searchable")).with_context(||format!("Missing read-only source row {needle}"))?;
            self.toggle_tooltip(i,false);
        }
        ensure!(!self.filters.iter().any(|f|f.enabled));
        let pct=self.filters.iter().position(|f|f.id=="equipment_filters.dps").context("DPS property")?;
        let explicit=self.filters.iter().position(|f|f.id=="explicit.stat_9187492").context("Melee mod")?;
        {
            let f=&mut self.filters[pct];f.low.clear();f.high.clear();f.enabled=true;
        }
        ensure!(self.current_query().is_err_and(|e|e.contains("Blank properties")));
        self.filters[pct].enabled=false;
        {
            let f=&mut self.filters[explicit];f.low.clear();f.high.clear();f.enabled=true;
        }
        let q=self.current_query().map_err(anyhow::Error::msg)?;
        let rows=q["query"]["stats"][0]["filters"].as_array().context("Presence clause")?;
        ensure!(rows.len()==1 && rows[0]["id"]=="explicit.stat_9187492" && rows[0].get("value").is_none(),"{q}");
        self.command(price_view::CLEAR_ITEM_FILTERS,0);
        if !self.all_mods && self.tooltip.iter().any(|r|r.index.is_none()) { self.expand_mods(); }
        println!("Read-only raw mod proof: unknown and duplicate-ID rows display; no inferred query stat; blank properties guarded, affix presence supported");
        self.verify_compact_geometry()?;
        Ok(())
    }

    pub(super) unsafe fn sable_live_regression(&mut self, scene:&str)->anyhow::Result<()>{
        use anyhow::{Context,ensure};
        let raw=SABLE_LIVE_REGRESSION;
        self.item_view(market::item(raw).map_err(anyhow::Error::msg)?,raw);
        ensure!(self.fixture && self.profile==crate::evaluate::Profile::Exact);
        self.command(price_view::CLEAR_ITEM_FILTERS,0);
        SendMessageW(self.c.currency,CB_SETCURSEL,0,0);
        SendMessageW(self.c.purchase,CB_SETCURSEL,0,0);
        SendMessageW(self.c.listed,CB_SETCURSEL,0,0);
        let q=|| [("explicit.stat_1509134228",268),("explicit.stat_9187492",3)];
        for (id,roll) in q(){
            let i=self.filters.iter().position(|f|f.id==id&&f.roll==Some(roll as f64)).context("Missing copied roll")?;
            let row=self.tooltip.iter().position(|l|l.index==Some(i)).context("Missing displayed roll")?;
            self.toggle_tooltip(row,false);
        }
        let actual=self.current_query().map_err(anyhow::Error::msg)?;
        let tests=&actual["query"];
        ensure!(tests["name"]=="Sable Edge" && tests["type"]=="Covetous Blade");
        ensure!(tests["status"]["option"]=="securable" && tests["filters"]["trade_filters"]["filters"]["price"].is_null(),"{actual}");
        let selected=tests["stats"][0]["filters"].as_array().context("Selected filters")?;
        ensure!(selected.len()==2 && tests["filters"]["misc_filters"].is_null(),"{actual}");
        for (id,n) in q(){
            ensure!(selected.iter().any(|f|f["id"]==id && f["value"]["min"]==n && f["value"].get("max").is_none()),"{actual}");
        }
        let compare=|phys:f64,melee:f64|{
            selected.iter().all(|f|{
                let val=if f["id"]=="explicit.stat_1509134228"{phys}else{melee};
                f["value"]["min"].as_f64().is_none_or(|min|val>=min)
                    && f["value"]["max"].as_f64().is_none_or(|max|val<=max)
            })
        };
        ensure!(compare(302.,3.) && !compare(267.,3.) && !compare(302.,2.));
        let slot=self.filters.iter().position(|f|f.id=="explicit.stat_1509134228").context("Phys criterion")?;
        self.filters[slot].high="287".into();
        let capped=self.current_query().map_err(anyhow::Error::msg)?;
        ensure!(capped["query"]["stats"][0]["filters"].as_array().is_some_and(|ff|ff.iter().any(|f|
            f["id"]=="explicit.stat_1509134228"&&f["value"]["max"]==287)));
        self.filters[slot].high.clear();
        let handoff=self.current_trade_link().map_err(anyhow::Error::msg)?;
        ensure!(handoff.starts_with("https://www.pathofexile.com/trade2/search/poe2/"));
        ensure!(self.offer_rows.is_empty() && self.market.is_none() && self.fixture_attempts==0);
        match scene {
            "sable-criteria-before" => {
                self.add_offer_page(market::Results::default());
                self.suggest_relaxation();
                ensure!(self.current_query().map_err(anyhow::Error::msg)?==actual,"No-match response changed a selected stat");
            },
            "sable-criteria-active" => {
                self.command(price_view::CRITERIA_REVIEW,0);
                let t=window_text(self.c.details);
                ensure!(t.contains("Min 268   |   Max —") && t.contains("Min 3   |   Max —") && t.contains("Instant Buyout"));
                let flag=self.filters.iter().position(|f|f.id=="misc_filters.corrupted:false")
                    .context("Uncorrupted review criterion")?;
                self.filters[flag].enabled=true;
                self.layout_price();
                ensure!(window_text(self.c.details).contains("Corrupted: No"));
                self.command(price_view::CLEAR_ITEM_FILTERS,0);
                let cleared=self.current_query().map_err(anyhow::Error::msg)?;
                ensure!(cleared["query"]["stats"][0]["filters"].as_array().is_some_and(Vec::is_empty));
                ensure!(cleared["query"]["filters"]["misc_filters"].is_null());
                ensure!(cleared["query"]["name"]==tests["name"] && cleared["query"]["status"]==tests["status"]);
                ensure!(!self.filters.iter().any(|f|f.enabled) && self.fixture_attempts==0);
                self.command(price_view::CRITERIA_REVIEW,0);
                for (id,_) in q(){
                    let i=self.filters.iter().position(|f|f.id==id).unwrap();
                    let row=self.tooltip.iter().position(|l|l.index==Some(i)).unwrap();
                    self.toggle_tooltip(row,false);
                }
                self.command(price_view::CRITERIA_REVIEW,0);
            },
            "sable-offer-full"|"sable-offer-partial"|"sable-eye-full"|"sable-eye-partial" => {
                let partial=scene.ends_with("partial");
                // A comparison record for the base, not a fabricated match
                // against the two exact search thresholds in the other proof.
                self.command(price_view::CLEAR_ITEM_FILTERS,0);
                let listing=market::overlay_listing_fixture(partial).map_err(|e|anyhow::anyhow!("{e}"))?;
                self.add_offer_page(market::Results{
                    total:1,available:1,considered:1,listings:vec![listing],..Default::default()
                });
                let body=if scene.starts_with("sable-eye-"){
                    self.peek_offer(0);
                    let (popup,_)=self.offer_peek.context("Missing listing preview window")?;
                    let r=crate::window_surface::root_rect(popup).context("Preview bounds")?;
                    let work=self.price_work_area.context("Preview work area")?;
                    ensure!(r.left>=work.left&&r.top>=work.top&&r.right<=work.right&&r.bottom<=work.bottom);
                    window_text(popup)
                }else{
                    self.show_selected_offer(false);
                    window_text(self.c.details)
                };
                ensure!(body.contains("228-383") && !body.contains("[Physical]") && body.contains("10 divine"),"{body}");
                ensure!(body.lines().filter(|l|l.contains("Requires Level: 65")).count()==1,"Required level missing or duplicated: {body}");
                if partial {
                    ensure!(body.contains("Modifier details not supplied by trade."));
                } else {
                    ensure!(body.contains("Explicit:") && body.contains("Implicit:"));
                }
            },
            _=>anyhow::bail!("Unknown Sable regression scene"),
        }
        println!("Sable regression: 268 min and 3 min, no maximums or hidden restrictions; stat IDs unchanged; fixture only");
        self.verify_compact_geometry()?;
        Ok(())
    }
}

use anyhow::ensure;

const UNIQUE: &str = "Item Class: Belts\nRarity: Unique\nHeadhunter\nHeavy Belt\n--------\nRequirements:\nLevel: 50\n--------\nItem Level: 79\n--------\n{ Implicit Modifier }\n29(20-30)% increased Stun Threshold (implicit)\nHas 1 Charm Slot (implicit)\n--------\n{ Unique Modifier }\nWhen you Kill a Rare Monster, you gain its Modifiers for 60 seconds\n{ Unique Modifier }\n+30(20-40) to Strength\n{ Unique Modifier }\n+30(20-40) to Dexterity\n{ Unique Modifier }\n+119(90-140) to maximum Life";
const SABLE: &str = "Item Class: Two Hand Swords\nRarity: Unique\nSable Edge\nCovetous Blade\n--------\nQuality: +20% (augmented)\nPhysical Damage: 320-485 (augmented)\nCritical Hit Chance: 5.00%\nAttacks per Second: 1.25\n--------\nRequirements:\nLevel: 65\n--------\nSockets: S S\n--------\nItem Level: 82\n--------\n36% increased Physical Damage (rune)\n--------\n{ Implicit Modifier }\nLeeches 18.57(15.00-20.00)% of Physical Damage as Life (implicit)\n--------\n{ Unique Modifier }\n268(250-350)% increased Physical Damage\n{ Unique Modifier }\n+3(1-3) to Level of all Melee Skills\n{ Unique Modifier }\n+18(11-21) to Strength\n+18(11-21) to Dexterity\n+18(11-21) to Intelligence\n--------\nNot Cultivated Vaal Unique\nModifiable";
const CRAFT: &str = "Item Class: Gloves\nRarity: Normal\nMassive Mitts\n--------\nArmour: 187\n--------\nRequirements:\nLevel: 80\n--------\nSockets: S S\n--------\nItem Level: 83";
const RARE: &str = "Item Class: Bows\nRarity: Rare\nWarmonger Bow\nWarmonger Bow\n--------\nQuality: +20% (augmented)\nPhysical Damage: 273-382 (augmented)\nCritical Hit Chance: 5.00%\nAttacks per Second: 1.38 (augmented)\n--------\nRequirements:\nLevel: 77\n--------\nSockets: S S\n--------\nItem Level: 79\n--------\n{ Prefix Modifier (Tier: 2) }\n162(150-169)% increased Physical Damage\n{ Prefix Modifier (Tier: 3) }\nAdds 14(11-14) to 30(28-31) Physical Damage\n{ Prefix Modifier (Tier: 3) }\n36(30-39)% increased Physical Damage\n+157(140-160) to Accuracy Rating\n{ Suffix Modifier (Tier: 1) }\nGrants 5(4-5) Life per Enemy Hit\n{ Suffix Modifier (Tier: 3) }\n+2 to Level of all Projectile Skills\n{ Suffix Modifier (Tier: 2) }\n15(14-16)% increased Attack Speed";

impl App {
    pub(super) unsafe fn reference_scene(&mut self, scene: &str) -> anyhow::Result<()> {
        ensure!(self.fixture, "Reference scenes are fixtures only");
        let sable = matches!(scene, "ref-sable" | "ref-sable-expanded");
        let (raw, name, asks, windows, total): (&str, &str, &[u32], &[i64], usize) = match scene {
            "ref-unique" => (
                UNIQUE,
                "Headhunter",
                &[
                    80, 100, 100, 100, 110, 120, 145, 150, 150, 155, 160, 170, 175, 180, 190, 195,
                    200, 210, 220, 230,
                ],
                &[2160, 2880, 264, 720, 720, 720, 48, 2160],
                43,
            ),
            "ref-sable" | "ref-sable-expanded" => (
                SABLE,
                "Sable Edge",
                &[
                    18, 20, 22, 24, 28, 30, 32, 44, 54, 58, 64, 68, 75, 80, 84, 90, 96, 105,
                ],
                &[0],
                18,
            ),
            "ref-craft" => (
                CRAFT,
                "Massive Mitts",
                &[
                    8, 11, 11, 12, 12, 19, 30, 30, 34, 35, 36, 50, 55, 60, 60, 60, 70, 75, 80,
                ],
                &[
                    7, 264, 336, 360, 192, 408, 144, 120, 504, 528, 528, 168, 552, 1440, 144, 408,
                    432,
                ],
                19,
            ),
            "ref-rare" => (
                RARE,
                "Warmonger Bow",
                &[50, 60, 60, 65, 65, 78, 80, 85, 95, 100],
                &[1, 120],
                38,
            ),
            _ => anyhow::bail!("Unknown reference fixture"),
        };
        let item = market::item(raw).map_err(anyhow::Error::msg)?;
        self.item_view(item, raw);
        // Set controls directly in the fixture. A CBN notification would
        // exercise dispatch instead of preserving the reference ledger.
        SendMessageW(self.c.currency, CB_SETCURSEL, 2, 0);
        SendMessageW(self.c.purchase, CB_SETCURSEL, 0, 0);
        if scene == "ref-rare" {
            self.select_price_profile(price_view::PROFILE_FIRST + 2);
        }
        if sable {
            const SELECTED: &[&str] = &[
                "req_filters.lvl",
                "implicit.stat_55876295",
                "explicit.stat_1509134228",
                "explicit.stat_9187492",
                "pseudo.pseudo_total_attributes",
                "misc_filters.mutated:false",
                "misc_filters.corrupted:false",
            ];
            for filter in &mut self.filters {
                if SELECTED.contains(&filter.id.as_str()) {
                    filter.enabled = true;
                    if filter.id == "req_filters.lvl" {
                        filter.low.clear();
                        filter.high = "65".into();
                    } else if let Some(roll) = filter.roll {
                        filter.low = roll.to_string();
                        filter.high.clear();
                    }
                }
            }
            self.refresh_price_mod_order();
            self.update_filter_count();
            self.layout_price();
            if scene == "ref-sable-expanded" {
                let list = self.c.tooltip;
                ensure!(!self.all_mods && SendMessageW(list, LB_GETCOUNT, 0, 0) > 0);
                self.expand_mods();
                ensure!(
                    self.all_mods && GetWindowLongW(list, GWL_STYLE) as u32 & WS_VISIBLE != 0,
                    "Expanded Sable modifiers not exposed"
                );
                for attr in ["strength", "dexterity", "intelligence"] {
                    ensure!(
                        self.filters
                            .iter()
                            .any(|f| f.caption.to_ascii_lowercase().contains(attr)),
                        "Expanded Sable source modifier missing {attr}"
                    );
                }
            }
        }
        self.listing_preference = Some(self.listing_options());
        let now = chrono::Utc::now();
        let listings = asks
            .iter()
            .enumerate()
            .map(|(i, &ask)| {
                let ilvl = match scene {
                    "ref-craft" if matches!(i, 13 | 15) => 84,
                    "ref-craft" => 83,
                    "ref-rare" if i == 0 => 82,
                    "ref-rare" => 80,
                    "ref-sable" | "ref-sable-expanded" => 82,
                    _ => 79,
                };
                let quality = match (scene, i) {
                    ("ref-craft", 13) => 22,
                    ("ref-craft", 16) => 26,
                    _ => 0,
                };
                let mut details = vec![
                    format!("Item level: {ilvl}"),
                    format!("Quality: +{quality}%"),
                ];
                match scene {
                    "ref-unique" => {
                        details.push("29% increased Stun Threshold".into());
                        details.push("Has 1 Charm Slot".into());
                        details.push(
                            "When you Kill a Rare Monster, you gain its Modifiers for 60 seconds"
                                .into(),
                        );
                    }
                    "ref-sable" | "ref-sable-expanded" => {
                        details.push("Leeches 18.57% of Physical Damage as Life".into());
                        details.push("268% increased Physical Damage".into());
                        details.push("+3 to Level of all Melee Skills".into());
                    }
                    "ref-craft" => {
                        details.push("Armour: 187".into());
                        details.push("Rune Sockets: 2".into());
                    }
                    _ => {
                        details.push("Grants 5 Life per Enemy Hit".into());
                        details.push("+2 to Level of all Projectile Skills".into());
                    }
                }
                market::Listing {
                    name: name.into(),
                    price: ask as f64,
                    currency: "exalted".into(),
                    age: (now
                        - if sable {
                            chrono::Duration::minutes(
                                [
                                    1, 2, 9, 22, 60, 180, 28, 7, 120, 153, 110, 332, 680, 404, 99,
                                    720, 800, 1030,
                                ][i],
                            )
                        } else {
                            chrono::Duration::hours(windows[i % windows.len()])
                        })
                    .to_rfc3339(),
                    details,
                    required_level: Some(match scene {
                        "ref-sable" | "ref-sable-expanded" => 65,
                        "ref-unique" => 50,
                        "ref-craft" => 80,
                        _ => 77,
                    }),
                    total_dps: match scene {
                        "ref-sable" | "ref-sable-expanded" => Some(
                            [
                                498., 509., 516., 527., 553., 574., 553., 597., 608., 620., 633.,
                                610., 651., 663., 648., 701., 718., 724.,
                            ][i],
                        ),
                        "ref-rare" => Some(if i == 0 { 433. } else { 419. }),
                        _ => None,
                    },
                    account: Some(format!("Seller{:02}", i + 1)),
                    seller_state: Some(market::SellerState::Online),
                }
            })
            .collect();
        self.add_offer_page(market::Results {
            total,
            considered: asks.len(),
            available: total,
            listings,
            more: None,
            handoff: None,
        });
        Ok(())
    }
}
impl App {
    pub(super) unsafe fn overlay31_proof(&mut self, scene: &str) -> anyhow::Result<()> {
        use anyhow::Context;
        ensure!(self.fixture);
        match scene {
            "overlay31-sable-compare" | "overlay31-narrow" => {
                self.fixture_work_area = Some(if scene == "overlay31-narrow" {
                    RECT{left:-640,top:-25,right:-10,bottom:800}
                } else {
                    // A roomy virtual work area makes 100/125/150 distinct.
                    // The narrow scene separately exercises scale clamping.
                    RECT{left:0,top:0,right:2560,bottom:1760}
                });
                self.sable_live_regression("sable-criteria-before")?;
                let original = self.current_query().map_err(anyhow::Error::msg)?;
                let listing = market::overlay_listing_fixture(false).map_err(|e| anyhow::anyhow!("{e}"))?;
                ensure!(listing.name.contains("Sable Edge"));
                let listings=(0..10).map(|i| {
                    let mut row=listing.clone();
                    row.account=Some(format!("Sample {:02}",i+1));
                    row.age=format!("{}m ago",(i+1)*7);
                    row.price=10.+f64::from(i);
                    row
                }).collect();
                self.add_offer_page(market::Results {total:10,considered:10,available:10,listings,..Default::default()});
                let mut event: MSG = std::mem::zeroed();
                let lp=(self.sp(10) as isize) | ((self.sp(8) as isize)<<16);
                SendMessageW(self.c.table,WM_MOUSEMOVE,0,lp);
                ensure!(PeekMessageW(&mut event,self.root,OFFER_HOVER,OFFER_HOVER,PM_REMOVE)!=0);
                ensure!(event.wParam==0 && event.lParam==self.c.table as isize);
                self.peek_offer(event.wParam);
                ensure!(!self.comparison_pinned() && self.offer_peek.is_some());
                SendMessageW(self.c.table,WM_LBUTTONUP,0,lp);
                ensure!(PeekMessageW(&mut event,self.root,OFFER_PREVIEW,OFFER_PREVIEW,PM_REMOVE)!=0);
                ensure!(event.wParam==0 && event.lParam==self.c.table as isize);
                ensure!(self.pin_offer(event.wParam) && self.comparison_pinned());
                let (popup,_) = self.offer_peek.context("missing pinned window")?;
                let keep=self.offer_peek;
                SendMessageW(self.c.table,0x02A3,0,0);
                while PeekMessageW(&mut event,self.root,OFFER_HOVER,OFFER_HOVER,PM_REMOVE)!=0 {
                    self.peek_offer(event.wParam);
                }
                SendMessageW(popup,WM_MOUSEMOVE,0,lp);
                ensure!(self.offer_peek==keep && self.comparison_pinned());
                let details = window_text(popup);
                ensure!(details.contains("Physical DPS: 381.88") && details.contains("Sample listed ask"), "{details}");
                let matched=self.comparison_matches();
                ensure!(matched==["277% increased Physical Damage","+3 to Level of all Melee Skills"],"{matched:?}");
                let root=crate::window_surface::root_rect(self.root).context("Item bounds")?;
                let cmp=crate::window_surface::root_rect(popup).context("Comparison bounds")?;
                let work=self.price_work_area.context("Work area")?;
                ensure!(cmp.left>=work.left&&cmp.right<=work.right&&cmp.top>=work.top&&cmp.bottom<=work.bottom);
                if scene=="overlay31-sable-compare" {
                    ensure!(cmp.left>=root.right||cmp.right<=root.left,"Cards must be adjacent");
                } else {
                    ensure!(cmp.left<root.right && cmp.right>root.left,"Narrow fallback not exercised");
                    ensure!(self.close_pinned_offer());
                }
                ensure!(self.current_query().map_err(anyhow::Error::msg)? == original && self.fixture_attempts == 0);
            },
            "overlay31-readonly" => self.unmapped_regression()?,
            "overlay31-rare" => self.reference_scene("ref-rare")?,
            "overlay31-normal" => self.reference_scene("ref-craft")?,
            "overlay31-magic" => {
                let raw = "Item Class: Rings
Rarity: Magic
Crimson Gold Ring of the Newt
--------
Item Level: 83
--------
+38% to Fire Resistance
+60 to maximum Life";
                self.item_view(market::item(raw).map_err(anyhow::Error::msg)?, raw);
                self.select_price_profile(price_view::PROFILE_FIRST);
                let q = self.current_query().map_err(anyhow::Error::msg)?;
                let rarity=q.pointer("/query/filters/type_filters/filters/rarity/option").context("Missing crafting rarity")?;
                ensure!(rarity == "magic" && q["query"]["type"]=="Gold Ring", "{q}");
            },
            _ => anyhow::bail!("Unknown .31 proof scene"),
        }
        ensure!(self.market.is_none() && self.fixture_attempts==0);
        println!("Overlay31 proof passed: {scene}");
        Ok(())
    }
}

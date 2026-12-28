//! Finishes are compiled once into public actor/item assets. Faction and
//! recipe names remain private. No palette update depends on a birth or loot.
use super::{fail, require, Failure, Manifest};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};
use tor_protocol::livery::{Emblem, Livery, Metal, Rgb, GUARD, SHIELD};

#[derive(Clone, Debug, Serialize, Deserialize, Default)]
#[serde(deny_unknown_fields)]
pub struct Liveries {
    #[serde(default)]
    pub(crate) presets: BTreeMap<String, Preset>,
    #[serde(default)]
    pub(crate) assignments: BTreeMap<String, String>,
    /// Optional ordered candidate list. Defaults to the ten founding colors.
    #[serde(default)]
    pub(crate) pool: Vec<String>,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Preset {
    pub(crate) parent: Option<String>,
    pub(crate) primary: Option<Rgb>,
    pub(crate) secondary: Option<Rgb>,
    pub(crate) metal: Option<Metal>,
    pub(crate) trim: Option<Rgb>,
    pub(crate) leather: Option<Rgb>,
    pub(crate) emblem: Option<Emblem>,
}

type Roster = BTreeMap<String, Vec<(String, String)>>;

impl Liveries {
    fn resolve(&self, name: &str) -> Result<Livery, Failure> {
        let mut at = Some(name);
        let mut seen = BTreeSet::new();
        let mut color = Livery::default();
        while let Some(key) = at {
            if let Some((_, base)) = Livery::PRESETS.iter().find(|(id, _)| *id == key) {
                return Ok(base.overlay(color));
            }
            require(seen.insert(key), "Cyclic livery parent")?;
            let preset = self
                .presets
                .get(key)
                .ok_or_else(|| fail(format!("Unknown livery preset {key}")))?;
            color = Livery {
                primary: preset.primary,
                secondary: preset.secondary,
                metal: preset.metal,
                trim: preset.trim,
                leather: preset.leather,
                emblem: preset.emblem,
            }
            .overlay(color);
            at = preset.parent.as_deref();
        }
        require(color != Livery::default(), "Empty livery preset")?;
        Ok(color)
    }
}

fn assets(colors: Livery) -> Result<(String, String), Failure> {
    Ok((
        colors
            .asset(GUARD)
            .ok_or_else(|| fail("Invalid guard finish"))?,
        colors
            .asset(SHIELD)
            .ok_or_else(|| fail("Invalid shield finish"))?,
    ))
}

pub(super) fn compile(manifest: &Manifest) -> Result<Roster, Failure> {
    let mut roster = Roster::new();
    let Some(config) = &manifest.liveries else {
        return Ok(roster);
    };
    require(
        config.presets.len() <= 64
            && config.assignments.len() <= Emblem::ALL.len()
            && config.pool.len() <= Emblem::ALL.len(),
        "Too many presets or assigned emblems",
    )?;
    for name in config.presets.keys() {
        require(
            super::asset_id(name)
                && name != "generate"
                && !Livery::PRESETS.iter().any(|(id, _)| id == name),
            "Invalid or reserved livery preset name",
        )?;
        config.resolve(name)?;
    }
    let mut reserved = BTreeSet::new();
    let mut generated = Vec::new();
    for (faction, name) in &config.assignments {
        require(
            manifest.factions.contains_key(faction),
            "Unknown livery faction",
        )?;
        if name == "generate" {
            generated.push(faction);
            continue;
        }
        let color = config.resolve(name)?;
        let mark = color
            .emblem
            .ok_or_else(|| fail("Assigned faction needs a visible emblem"))?;
        require(
            reserved.insert(mark as u8),
            "Factions must use distinct emblems",
        )?;
        roster.insert(faction.clone(), vec![assets(color)?]);
    }
    let mut candidates = Vec::new();
    let mut marks = BTreeSet::new();
    let mut add = |color: Livery| -> Result<(), Failure> {
        let mark = color
            .emblem
            .ok_or_else(|| fail("Generated livery needs a visible emblem"))?
            as u8;
        require(marks.insert(mark), "Duplicate emblem in generation pool")?;
        if !reserved.contains(&mark) {
            candidates.push(assets(color)?);
        }
        Ok(())
    };
    if config.pool.is_empty() {
        for (_, color) in Livery::PRESETS {
            add(color)?;
        }
    } else {
        for name in &config.pool {
            add(config.resolve(name)?)?;
        }
    }
    require(
        generated.len() <= candidates.len(),
        "Not enough distinct generated emblems",
    )?;
    for key in generated {
        roster.insert(key.clone(), candidates.clone());
    }
    Ok(roster)
}

/// Apply every candidate to the public shapes already in the forecast.
/// Deduplicate generated pools before expanding the cross product.
pub(super) fn forecast(manifest: &Manifest, assets: &mut BTreeSet<String>) {
    if manifest.liveries.is_none() {
        return;
    }
    let Ok(roster) = compile(manifest) else {
        return;
    };
    let choices: BTreeSet<_> = roster.into_values().flatten().collect();
    let mut variants = BTreeSet::new();
    for (guard, shield) in choices {
        variants.extend(assets.iter().filter_map(|base| {
            tor_simulation::creatures::Content::liveried_asset(base, (&guard, &shield))
        }));
        variants.insert(guard);
        variants.insert(shield);
    }
    assets.append(&mut variants);
}

#[cfg(test)]
mod tests {
    use super::*;
    fn example() -> Manifest {
        let mut m: Manifest =
            toml::from_str(include_str!("../../../scenarios/two-room/scenario.toml")).unwrap();
        for f in ["house-a", "house-b", "third", "fourth"] {
            m.factions.insert(f.into(), BTreeSet::new());
        }
        m.liveries = Some(
            toml::from_str(
                r#"
 [presets.harbor]
 parent="royal"
 primary=[12,145,187]
 [presets.port]
 parent="harbor"
 secondary=[90,104,134]
 emblem="oak-leaf"
 [presets.fleet]
 parent="harbor"
 trim=[227,154,87]
 [assignments]
 house-a="port"
 house-b="fleet"
 third="generate"
 fourth="generate"
 "#,
            )
            .unwrap(),
        );
        m
    }
    #[test]
    fn livery_branches_preserve_independent_finishes_and_forecast_all_possible_gear() {
        let mut m = example();
        let before = compile(&m).unwrap();
        let branch = |key: &str| Livery::from_asset(&before[key][0].0).unwrap();
        assert_eq!(branch("house-a").primary, Some(Rgb([12, 145, 187])));
        assert_eq!(branch("house-a").trim, Livery::ROYAL.trim);
        assert_eq!(branch("house-b").secondary, Livery::ROYAL.secondary);
        assert_eq!(branch("house-b").emblem, Some(Emblem::FleurDeLis));
        assert_eq!(before["third"].len(), 8);
        for (guard, shield) in &before["third"] {
            assert_eq!(Livery::from_asset(guard), Livery::from_asset(shield));
            assert!(!matches!(
                Livery::from_asset(guard).unwrap().emblem,
                Some(Emblem::FleurDeLis | Emblem::OakLeaf)
            ));
        }
        m.liveries
            .as_mut()
            .unwrap()
            .presets
            .get_mut("port")
            .unwrap()
            .trim = Some(Rgb([1, 2, 3]));
        let after = compile(&m).unwrap();
        assert_ne!(before["house-a"], after["house-a"]);
        assert_eq!(before["house-b"], after["house-b"]);
    }
    #[test]
    fn livery_forecast_covers_outfits_and_weapons_without_wildlife_or_nested_finishes() {
        let m = example();
        let shapes = [
            "creature.monstrous-humanoid.equine.centaur",
            "creature.undead.incorporeal.ghost",
            "item.armor.head.fedora",
            "item.weapon.sword.long",
            "item.armor.cloak.robe",
        ];
        let mut assets: BTreeSet<_> = shapes.into_iter().map(str::to_owned).collect();
        assets.insert("creature.animal.bird.emu".into());
        forecast(&m, &mut assets);
        for pair in compile(&m).unwrap().into_values().flatten() {
            let finish = Livery::from_asset(&pair.0).unwrap();
            for base in shapes {
                assert!(assets.contains(&finish.asset(base).unwrap()));
            }
        }
        assert_eq!(
            assets
                .iter()
                .filter(|s| s.starts_with("creature.animal.bird"))
                .count(),
            1
        );
        let once = assets.clone();
        forecast(&m, &mut assets);
        assert_eq!(assets, once);
    }

    #[test]
    fn livery_rejects_cycles_ambiguous_heraldry_and_unassigned_references() {
        let m = example();
        compile(&m).unwrap();
        for (id, key) in [
            ("house-a", "fleet"),
            ("unknown", "royal"),
            ("house-a", "missing"),
        ] {
            let mut bad = m.clone();
            bad.liveries
                .as_mut()
                .unwrap()
                .assignments
                .insert(id.into(), key.into());
            assert!(compile(&bad).is_err());
        }
        let mut bad = m.clone();
        bad.liveries.as_mut().unwrap().pool = vec!["solar".into()];
        assert!(compile(&bad).is_err());
        let mut bad = m;
        bad.liveries
            .as_mut()
            .unwrap()
            .presets
            .get_mut("harbor")
            .unwrap()
            .parent = Some("port".into());
        assert!(compile(&bad).is_err());
    }
}

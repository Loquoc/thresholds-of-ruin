//! Valid renderer/transport fixtures, without a window or a simulation dependency.
use super::*;
use tor_protocol::{BranchId, InputContext, ReplyContext, StreamContext, StreamCursor, StreamId};

pub(crate) fn view(revision: u64) -> View {
    let context = StreamContext {
        stream: StreamId("test".into()),
        epoch: 0,
    };
    let branch = BranchId("test".into());
    View {
        shown: ReplyContext {
            snapshot: tor_protocol::SnapshotId(format!("fixture-display-{revision}")),
            input: InputContext {
                stream: context.clone(),
                readiness_revision: 0,
            },
            actor: ActorId(1),
            branch: branch.clone(),
            cursor: StreamCursor {
                sequence: revision,
                tick: 0,
            },
            revision,
        },
        context,
        branch,
        picture_sequence: revision,
        picture_current: true,
        feet: Position { x: 0, y: 0, z: 0 },
        atmosphere: None,
        cell_styles: Vec::new(),
        visible: vec![],
        echoes: Vec::new(),
        has_planes: false,
        object_models: Default::default(),
        memory: vec![],
        actors: vec![],
        palette_creatures: vec![],
        items: vec![],
        inventory: vec![],
        equipment: Default::default(),
        holds: vec![],
        abilities: vec![],
        identify: None,
        narration: vec![],
        perceived: vec![],
        status: Default::default(),
        hud: Default::default(),
        hp: None,
        attributes: None,
        has_control: false,
        can_act: false,
        history: vec![],
        chart_kinds: vec![],
        places: vec![],
        can_resume: false,
        can_cancel: false,
        tick: 0,
        revision,
        events: vec![],
        work: vec![],
        public_effects: vec![],
        activity: Default::default(),
        travel: None,
    }
}

/// A peaceful creature standing at the origin, told apart by its id.
pub(crate) fn actor(id: u8) -> tor_client_3d_model::Actor {
    tor_client_3d_model::Actor {
        appearance_seed: None,
        gender: None,
        model: tor_client_3d_model::CreatureModel::Placeholder,
        wearing: Default::default(),
        attire: Default::default(),
        id: ActorTarget::from_digest([id; 32]),
        name: String::new(),
        description: String::new(),
        position: Position { x: 0, y: 0, z: 0 },
        hostile: false,
        injury: None,
        airborne: false,
        is_self: false,
    }
}

pub(crate) fn input(command: Cmd) -> tor_client_3d_model::Input {
    tor_client_3d_model::Input {
        shown: view(0).shown,
        command,
    }
}

/// Count actual asset publications, independent of the map's internal cache.
pub(crate) fn image_modifications(app: &mut App, image: &Handle<Image>) -> usize {
    use bevy::asset::AssetEvent;
    app.world_mut()
        .resource_mut::<Messages<AssetEvent<Image>>>()
        .drain()
        .filter(|event| matches!(event, AssetEvent::Modified { id } if *id == image.id()))
        .count()
}

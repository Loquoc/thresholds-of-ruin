//! The lamps near the camera, where the vertex shader can read them. The engine
//! binds its own light lists for fragments only.
use crate::render_profile::{RenderProfile, RockLighting};
use bevy::{
    asset::{uuid_handle, RenderAssetUsages},
    pbr::ExtractedPointLight,
    prelude::*,
    render::{
        render_asset::RenderAssets,
        render_resource::{
            Extent3d, Origin3d, TexelCopyBufferLayout, TexelCopyTextureInfo, TextureAspect,
            TextureDimension, TextureFormat,
        },
        renderer::RenderQueue,
        texture::GpuImage,
        view::ExtractedView,
        ExtractSchedule, MainWorld, Render, RenderApp, RenderSystems,
    },
};

/// More lamps than a scene on a small GPU keeps lit at once.
const MOST: usize = 31;
/// The count, then two texels for each lamp.
const WIDTH: usize = 1 + 2 * MOST;

type Table = [[f32; 4]; WIDTH];

/// Read by the painted rock's and the compact figures' vertex shaders.
pub(crate) const TABLE: Handle<Image> = uuid_handle!("5e2b8c14-93fd-4a67-8f0b-c6d1a47e2935");

fn empty() -> Image {
    let size = Extent3d {
        width: WIDTH as u32,
        ..default()
    };
    // No lamps until the first frame fills it.
    Image::new_fill(
        size,
        TextureDimension::D2,
        &[0; 16],
        TextureFormat::Rgba32Float,
        RenderAssetUsages::RENDER_WORLD,
    )
}

/// Whether anything drawn this frame reads the table.
#[derive(Resource, Default)]
struct Read(bool);

pub(crate) fn install(app: &mut App) {
    if let Some(mut images) = app.world_mut().get_resource_mut::<Assets<Image>>() {
        images
            .insert(&TABLE, empty())
            .expect("a fixed handle is always free");
    }
    if let Some(render) = app.get_sub_app_mut(RenderApp) {
        render
            .init_resource::<Read>()
            .add_systems(ExtractSchedule, wanted)
            .add_systems(Render, write.in_set(RenderSystems::PrepareBindGroups));
    }
}

fn wanted(main: Res<MainWorld>, mut read: ResMut<Read>) {
    read.0 = main
        .get_resource::<RenderProfile>()
        .is_some_and(|profile| profile.rock_lighting == RockLighting::Diffuse);
}

fn write(
    read: Res<Read>,
    images: Res<RenderAssets<GpuImage>>,
    queue: Res<RenderQueue>,
    points: Query<&ExtractedPointLight>,
    views: Query<&ExtractedView, With<bevy::camera::Camera3d>>,
    mut last: Local<Option<Table>>,
) {
    let Some(image) = images.get(&TABLE).filter(|_| read.0) else {
        return;
    };
    let eye = views
        .iter()
        .next()
        .map_or(Vec3::ZERO, |view| view.world_from_view.translation());
    let found = points
        .iter()
        .filter(|light| light.spot_light_angles.is_none() && light.intensity > 0.0)
        .map(|light| Lamp {
            at: light.transform.translation(),
            color: light.color.to_vec3() * light.intensity,
            range: light.range,
        })
        .collect();
    let table = fill(found, eye);
    if last.as_ref() == Some(&table) {
        return;
    }
    queue.write_texture(
        TexelCopyTextureInfo {
            texture: &image.texture,
            mip_level: 0,
            origin: Origin3d::ZERO,
            aspect: TextureAspect::All,
        },
        bytemuck::cast_slice(&table),
        TexelCopyBufferLayout {
            offset: 0,
            bytes_per_row: Some(16 * WIDTH as u32),
            rows_per_image: None,
        },
        Extent3d {
            width: WIDTH as u32,
            ..default()
        },
    );
    *last = Some(table);
}

struct Lamp {
    at: Vec3,
    color: Vec3,
    range: f32,
}

/// The lamps nearest the eye, in the layout `lamplight` in lamps.wesl reads.
fn fill(mut lamps: Vec<Lamp>, eye: Vec3) -> Table {
    if lamps.len() > MOST {
        lamps.sort_by(|a, b| {
            let away = |lamp: &Lamp| lamp.at.distance_squared(eye);
            away(a).total_cmp(&away(b))
        });
        lamps.truncate(MOST);
    }
    let mut table = [[0.0; 4]; WIDTH];
    table[0][0] = lamps.len() as f32;
    for (texels, lamp) in table[1..].as_chunks_mut::<2>().0.iter_mut().zip(&lamps) {
        texels[0] = lamp.at.extend(0.0).to_array();
        texels[1] = lamp
            .color
            .extend(1.0 / (lamp.range * lamp.range))
            .to_array();
    }
    table
}

#[cfg(test)]
mod tests {
    use super::*;

    fn lamp(x: f32) -> Lamp {
        Lamp {
            at: Vec3::new(x, 0.0, 0.0),
            color: Vec3::new(3.0, 2.0, 1.0),
            range: 4.0,
        }
    }

    #[test]
    fn the_table_counts_its_lamps_and_keeps_the_nearest() {
        let empty = fill(Vec::new(), Vec3::ZERO);
        assert_eq!(empty, [[0.0; 4]; WIDTH]);
        let two = fill(vec![lamp(1.0), lamp(2.0)], Vec3::ZERO);
        assert_eq!(two[0][0], 2.0);
        assert_eq!(two[1], [1.0, 0.0, 0.0, 0.0]);
        assert_eq!(two[2], [3.0, 2.0, 1.0, 0.0625]);
        assert_eq!(two[3][0], 2.0);
        assert_eq!(two[5], [0.0; 4]);
        let crowd = (0..40).map(|x| lamp(x as f32)).collect();
        let kept = fill(crowd, Vec3::X * 39.0);
        assert_eq!(kept[0][0], MOST as f32);
        let farthest = kept[1..].iter().step_by(2).map(|t| t[0]).reduce(f32::min);
        assert_eq!(farthest, Some(9.0));
    }
}

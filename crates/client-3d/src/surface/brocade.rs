//! A single embroidered textile shared by all fitted copes. Draw the pattern
//! in cloth coordinates so it follows the folds and scales with the wearer.
use super::*;
use bevy::image::ImageSampler;

pub(crate) const MATERIAL: Handle<StandardMaterial> =
    uuid_handle!("0d63a51e-a89c-488d-bfec-a48bf60d30a2");
const SIZE: usize = 512;
const CREAM: [u8; 4] = [237, 213, 164, 255];
const BLUE: [u8; 4] = [22, 58, 91, 255];
const GOLD: [u8; 4] = [214, 132, 40, 255];
const LIGHT: [u8; 4] = [255, 211, 105, 255];
const BRONZE: [u8; 4] = [143, 70, 23, 255];
/// The lining samples a single unstitched point along the blue selvage.
pub(crate) const LINING: [f32; 2] = [10.5 / SIZE as f32, 0.5];

pub(crate) struct BrocadePlugin;

impl Plugin for BrocadePlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(
            Update,
            install
                .before(super::sync_model_surface_table)
                .before(super::upgrade_model_materials),
        );
    }
}

// Worker worlds only carry the stable material ID. Allocate the image in
// the rendering world on first use, including StandardMaterial-only previews.
fn install(
    added: Query<&MeshMaterial3d<StandardMaterial>, Added<MeshMaterial3d<StandardMaterial>>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    mut images: ResMut<Assets<Image>>,
) {
    if materials.contains(&MATERIAL) || !added.iter().any(|m| m.0 == MATERIAL) {
        return;
    }
    materials
        .insert(
            MATERIAL.id(),
            StandardMaterial {
                base_color_texture: Some(images.add(weave())),
                ..SurfaceRecipe::WOOL.to_standard_material()
            },
        )
        .expect("brocade uses a fixed UUID");
}

struct Cloth(Vec<[u8; 4]>);

impl Cloth {
    // One half of a symmetrical motif, measured outwards from the spine.
    fn dab(&mut self, at: Vec2, r: f32, color: [u8; 4]) {
        let min = (at - Vec2::splat(r)).floor().max(Vec2::ZERO).as_uvec2();
        let max = (at + Vec2::splat(r))
            .ceil()
            .min(Vec2::new(255., 511.))
            .as_uvec2();
        for y in min.y..=max.y {
            for x in min.x..=max.x {
                if Vec2::new(x as f32 + 0.5, y as f32 + 0.5).distance_squared(at) <= r * r {
                    self.0[y as usize * SIZE / 2 + x as usize] = color;
                }
            }
        }
    }
    /// Tapered satin stitch along a quadratic curve. The dark cord underneath
    /// separates neighbouring gold threads on both cream and navy.
    fn stitch(&mut self, a: Vec2, b: Vec2, c: Vec2, width: f32) {
        let steps = ((a.distance(b) + b.distance(c)) * 1.5).ceil().max(1.) as usize;
        for (extra, offset, color) in [(1., 0.6, BRONZE), (0., 0., GOLD), (-1.2, -0.75, LIGHT)] {
            for i in 0..=steps {
                let t = i as f32 / steps as f32;
                let p = a.lerp(b, t).lerp(b.lerp(c, t), t);
                let r = 0.65 + width * 4. * t * (1. - t) + extra;
                if r > 0. {
                    self.dab(p + Vec2::Y * offset, r, color);
                }
            }
        }
    }
    fn sprig(&mut self, y: f32, scale: f32) {
        let p = |x, h| Vec2::new(x * scale, y + h * scale);
        self.stitch(p(0., 0.), p(13., -23.), p(47., -32.), 2.);
        self.stitch(p(10., -13.), p(19., -42.), p(43., -47.), 5.);
        self.stitch(p(25., -23.), p(53., -52.), p(64., -29.), 3.8);
        self.stitch(p(64., -29.), p(68., -12.), p(48., -17.), 3.);
        self.dab(p(48., -17.), 4., GOLD);
        self.stitch(p(0., -12.), p(14., -35.), p(0., -59.), 5.);
    }
}

fn weave() -> Image {
    let mut cloth = Cloth(vec![CREAM; SIZE * SIZE / 2]);
    for (i, pixel) in cloth.0.iter_mut().enumerate() {
        let x = i % 256;
        let y = i / 256;
        let hem = 511 - y;
        let side = 255 - x;
        *pixel = match side {
            0..=2 | 16..=17 => LIGHT,
            3..=5 | 14..=15 => GOLD,
            6..=13 => BLUE,
            _ => match hem {
                0..=3 | 8..=9 | 60..=61 | 67..=69 => LIGHT,
                4..=7 | 62..=66 => GOLD,
                10..=59 => BLUE,
                _ if x < 2 => BRONZE,
                _ if x < 4 => GOLD,
                _ => CREAM,
            },
        };
    }
    for (y, s) in [
        (97., 1.25),
        (173., 1.18),
        (245., 1.1),
        (315., 1.),
        (383., 1.),
        (445., 1.),
    ] {
        cloth.sprig(y, s);
    }
    // A second rhythm of smaller branching motifs above the hem.
    for x in [95.0f32, 185.] {
        let p = |u: f32, v: f32| Vec2::new(x + u, 443. + v);
        for sign in [-1., 1.] {
            cloth.stitch(p(0., 0.), p(14. * sign, -28.), p(37. * sign, -23.), 3.5);
            cloth.stitch(p(0., -4.), p(3. * sign, -39.), p(19. * sign, -46.), 4.);
        }
        cloth.stitch(p(0., 0.), p(0., -38.), p(0., -63.), 3.);
    }
    for n in 0..5 {
        let x = 23. + 47. * n as f32;
        let p = |u: f32, v: f32| Vec2::new(x + u, 477. + v);
        for sign in [-1., 1.] {
            cloth.stitch(p(0., -21.), p(12. * sign, 0.), p(23. * sign, 0.), 2.);
            cloth.stitch(p(0., 21.), p(12. * sign, 0.), p(23. * sign, 0.), 2.);
        }
        cloth.dab(p(0., 0.), 5., GOLD);
        cloth.dab(p(0., -1.), 2.5, LIGHT);
    }
    let mut pixels = Vec::with_capacity(SIZE * SIZE);
    for row in cloth.0.as_chunks::<{ SIZE / 2 }>().0 {
        pixels.extend(row.iter().rev().chain(row).copied());
    }
    mipmapped(pixels)
}

/// Average in linear light to preserve fine gold threads in distant views.
fn mipmapped(mut pixels: Vec<[u8; 4]>) -> Image {
    let linear: [f32; 256] = std::array::from_fn(|i| Srgba::gamma_function(i as f32 / 255.));
    let mut bytes = Vec::with_capacity((4 * SIZE * SIZE - 1) / 3 * 4);
    let mut side = SIZE;
    loop {
        bytes.extend_from_slice(pixels.as_flattened());
        if side == 1 {
            break;
        }
        for y in 0..side / 2 {
            for x in 0..side / 2 {
                let i = 2 * (y * side + x);
                let mut color = [255; 4];
                let square = [
                    pixels[i],
                    pixels[i + 1],
                    pixels[i + side],
                    pixels[i + side + 1],
                ];
                if square.iter().all(|v| *v == square[0]) {
                    color = square[0];
                } else {
                    for c in 0..3 {
                        let mean = square.iter().map(|v| linear[v[c] as usize]).sum::<f32>() * 0.25;
                        color[c] = (Srgba::gamma_function_inverse(mean) * 255.).round() as u8;
                    }
                }
                pixels[y * (side / 2) + x] = color;
            }
        }
        side /= 2;
        pixels.truncate(side * side);
    }
    let mut image = Image::new_uninit(
        Extent3d {
            width: SIZE as u32,
            height: SIZE as u32,
            depth_or_array_layers: 1,
        },
        TextureDimension::D2,
        TextureFormat::Rgba8UnormSrgb,
        RenderAssetUsages::RENDER_WORLD,
    );
    image.texture_descriptor.mip_level_count = SIZE.ilog2() + 1;
    image.data = Some(bytes);
    image.sampler = ImageSampler::linear();
    image
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::props::{PropLibrary, PropMaterials};
    use crate::render_profile::RenderProfile;

    #[test]
    fn full_chain_keeps_the_lining_plain_and_threads_symmetric() {
        let image = weave();
        let data = image.data.unwrap();
        assert_eq!(image.texture_descriptor.mip_level_count, 10);
        assert_eq!(data.len(), 1_398_100);
        let pixels = data.as_chunks::<4>().0;
        assert!(pixels.iter().all(|p| p[3] == 255));
        assert_eq!(pixels[SIZE * SIZE / 2 + 10], BLUE);
        assert_eq!(pixels[SIZE * SIZE / 2 + 80], CREAM);
        assert!(pixels[..SIZE * SIZE].iter().filter(|p| **p == GOLD).count() > 3000);
        for row in pixels[..SIZE * SIZE].as_chunks::<SIZE>().0 {
            assert!(row.iter().eq(row.iter().rev()));
        }
        // Half white and half black downsample to sRGB 188 in linear light.
        let stripe = mipmapped(
            (0..SIZE * SIZE)
                .map(|i| if i % 2 == 0 { [255; 4] } else { [0, 0, 0, 255] })
                .collect(),
        );
        assert_eq!(
            stripe.data.unwrap().last_chunk::<4>(),
            Some(&[188, 188, 188, 255])
        );
    }

    #[test]
    fn only_the_first_cope_bakes_an_image_and_profile_changes_keep_it() {
        let mut app = App::new();
        let mut standard = Assets::<StandardMaterial>::default();
        let palette = PropMaterials::new(&mut standard);
        app.insert_resource(PropLibrary::new(palette))
            .insert_resource(standard)
            .init_resource::<Assets<Image>>()
            .init_resource::<Assets<ModelMaterial>>()
            .init_resource::<ModelSurfaceTable>()
            .insert_resource(RenderProfile::full())
            .add_plugins(BrocadePlugin)
            .add_systems(
                Update,
                (sync_model_surface_table, upgrade_model_materials).chain(),
            );
        app.update();
        assert!(app.world().resource::<Assets<Image>>().is_empty());
        let first = app.world_mut().spawn(MeshMaterial3d(MATERIAL)).id();
        app.update();
        let material = app
            .world()
            .get::<MeshMaterial3d<ModelMaterial>>(first)
            .unwrap()
            .0
            .clone();
        let texture = app
            .world()
            .resource::<Assets<StandardMaterial>>()
            .get(&MATERIAL)
            .unwrap()
            .base_color_texture
            .clone()
            .unwrap();
        assert_eq!(
            app.world()
                .resource::<Assets<ModelMaterial>>()
                .get(&material)
                .unwrap()
                .base
                .base_color_texture
                .as_ref(),
            Some(&texture)
        );
        let second = app.world_mut().spawn(MeshMaterial3d(MATERIAL)).id();
        app.insert_resource(RenderProfile::low());
        app.update();
        assert_eq!(
            app.world()
                .get::<MeshMaterial3d<ModelMaterial>>(second)
                .unwrap()
                .0,
            material
        );
        assert_eq!(
            app.world()
                .resource::<Assets<ModelMaterial>>()
                .get(&material)
                .unwrap()
                .base
                .base_color_texture
                .as_ref(),
            Some(&texture)
        );
        assert_eq!(app.world().resource::<Assets<Image>>().len(), 1);
    }
}

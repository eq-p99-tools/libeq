#![allow(clippy::doc_overindented_list_items)]
//! # An Everquest .wld file loader
//! This is a work in progress but already loads enough data from wld files to be able to do some
//! basic rendering of models. The interface has been heavily influenced by the
//! [glTF](https://github.com/gltf-rs/gltf) crate. Parts of the wld file format are still not well
//! understood and future understanding may influence the api of this crate.
//!
//! # Examples
//! ```ignore
//! let archive = eq_archive::read("gfaydark.s3d").unwrap();
//! let wld_data = archive.get("gfaydark.wld").unwrap();
//!
//! let wld = eq_wld::load(&wld_data).unwrap();
//!
//! // Iterate over meshes
//! for mesh in wld.meshes() {
//!     let name = mesh.name();
//!     let positions = mesh.positions();
//!     let normals = mesh.normals();
//!     let texture_coordinates = mesh.texture_coordinates();
//!     let indices = mesh.indices();
//!     let center = mesh.center();
//!     ...
//! }
//!
//! // Iterate over materials
//! for material in wld.materials() {
//!     let name = material.name();
//!     let texture = material.base_color_texture();
//!     let texture_source = texture.source();
//!     ...
//! }
//! ```
//!
//! # Acknowledgements
//! This project wouldn't have been possible without Windcatcher's [WLD File Reference](https://eqemu.gitbook.io/server/categories/zones/customizing-zones/wld-file-reference).
//! Some documentation has been reproduced as comments within the parser module. Names of file
//! fragments have been changed when another term from the [glTF reference](https://www.khronos.org/files/gltf20-reference-guide.pdf)
//! seemed like a better fit. The goal is that this will be usable in more modern engines and
//! hopefully the names used are more familiar in that context.
//!
pub mod parser;

use parser::{
    Actor, ActorDef, DmSprite, DmSpriteDef2, DmSpriteDef2FaceEntry, DmTrackDef2, FragmentRef,
    MaterialDef, RenderMethod, SimpleSpriteDef, SimpleSpriteDefFlags, WldDoc, WldDocError,
};
use std::error::Error;
use std::fmt;

/// A wld file that could not be read, or a part of one that does not hold
/// together (a reference or a count that points outside the file's lists).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WldError(String);

impl WldError {
    /// What was wrong, in words.
    pub fn message(&self) -> &str {
        &self.0
    }

    /// The parser's errors in words: how many there were, and the first.
    fn parse(errors: &[WldDocError<'_>]) -> Self {
        match errors {
            [] => Self("no error was given".to_owned()),
            [only] => Self(only.to_string()),
            [first, ..] => Self(format!("{} errors, the first: {first}", errors.len())),
        }
    }
}

impl fmt::Display for WldError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "failed to read wld: {}", self.0)
    }
}

impl Error for WldError {}

pub struct Wld(WldDoc);

/// Load and parse a wld file from a slice.
///
/// Data that cannot be parsed is an error ([WldError], boxed), never a panic.
pub fn load(data: &[u8]) -> Result<Wld, Box<dyn Error>> {
    Ok(Wld::load(data)?)
}

impl From<WldDoc> for Wld {
    /// The model view of a document that is already parsed.
    fn from(doc: WldDoc) -> Self {
        Self(doc)
    }
}

impl Wld {
    fn load(data: &[u8]) -> Result<Wld, WldError> {
        WldDoc::parse(data)
            .map(Wld)
            .map_err(|errors| WldError::parse(&errors))
    }

    /// The parsed document this view reads, for what the view has no name for.
    pub fn doc(&self) -> &WldDoc {
        &self.0
    }

    /// Gives back the parsed document.
    pub fn into_doc(self) -> WldDoc {
        self.0
    }

    /// Iterate over all meshes in the wld file.
    pub fn meshes(&self) -> impl Iterator<Item = Mesh<'_>> {
        self.0
            .fragment_iter::<DmSpriteDef2>()
            .map(move |fragment| Mesh {
                doc: &self.0,
                fragment,
            })
    }

    /// Iterate over all materials in the wld file.
    pub fn materials(&self) -> impl Iterator<Item = Material<'_>> {
        self.0
            .fragment_iter::<MaterialDef>()
            .map(move |fragment| Material {
                doc: &self.0,
                fragment,
            })
    }

    /// Iterate over all the objects in the wld file.
    pub fn objects(&self) -> impl Iterator<Item = ObjectLocation<'_>> {
        self.0
            .fragment_iter::<Actor>()
            .map(move |fragment| ObjectLocation {
                doc: &self.0,
                fragment,
            })
    }

    /// Iterate over all the objects in the wld file.
    pub fn models(&self) -> impl Iterator<Item = Model<'_>> {
        self.0
            .fragment_iter::<ActorDef>()
            .map(move |fragment| Model {
                doc: &self.0,
                fragment,
            })
    }
}

/// What a mesh's stored coordinates are multiplied by: 1 / 2^`scale`, for any
/// scale a file can hold.
fn unscale(scale: u16) -> f32 {
    0.5f32.powi(i32::from(scale))
}

#[derive(Debug)]
pub struct MeshAnimatedVertices<'a> {
    doc: &'a WldDoc,
    fragment: &'a DmTrackDef2,
}

impl<'a> MeshAnimatedVertices<'a> {
    /// The name of the mesh
    pub fn name(&self) -> Option<&str> {
        self.doc.get_string(self.fragment.name_reference)
    }

    /// The "frames" of the animated mesh; each being an array of new vertex positions
    pub fn frames(&self) -> Vec<Vec<[f32; 3]>> {
        let scale = unscale(self.fragment.scale);
        self.fragment
            .frames
            .iter()
            .map(|vertices| {
                vertices
                    .iter()
                    .map(|v| [v.0 as f32 * scale, v.2 as f32 * scale, v.1 as f32 * scale])
                    .collect()
            })
            .collect()
    }
}

#[derive(Debug)]
pub struct Mesh<'a> {
    doc: &'a WldDoc,
    fragment: &'a DmSpriteDef2,
}

impl<'a> Mesh<'a> {
    /// The name of the mesh
    pub fn name(&self) -> Option<&str> {
        self.doc.get_string(self.fragment.name_reference)
    }

    pub fn center(&self) -> (f32, f32, f32) {
        let (x, z, y) = self.fragment.center;
        (x, y, z)
    }

    /// The positions of the vertices that make up this mesh.
    pub fn positions(&self) -> Vec<[f32; 3]> {
        let scale = unscale(self.fragment.scale);
        self.fragment
            .positions
            .iter()
            .map(|v| [v.0 as f32 * scale, v.2 as f32 * scale, v.1 as f32 * scale])
            .collect()
    }

    /// The vertex normals of the mesh.
    pub fn normals(&self) -> Vec<[f32; 3]> {
        self.fragment
            .vertex_normals
            .iter()
            .map(|v| {
                [
                    (v.0 as f32) / 127.0,
                    (v.2 as f32) / 127.0,
                    (v.1 as f32) / 127.0,
                ]
            })
            .collect()
    }

    /// The coordinates used to map textures to this mesh, in texture widths.
    pub fn texture_coordinates(&self) -> Vec<[f32; 2]> {
        self.fragment.texture_coordinates.normalized()
    }

    /// Indices into the positions vector of this mesh. Expects that the mesh will be drawn as
    /// a triangle list.
    pub fn indices(&self) -> Vec<u32> {
        self.fragment
            .faces
            .iter()
            .flat_map(|v| {
                vec![
                    v.vertex_indexes.0 as u32,
                    v.vertex_indexes.1 as u32,
                    v.vertex_indexes.2 as u32,
                ]
                .into_iter()
            })
            .collect()
    }

    /// Vertices that should be part of the collision mesh
    pub fn collision_indices(&self) -> Vec<u32> {
        self.fragment
            .faces
            .iter()
            .filter(|p| 0x0010 & p.flags == 0)
            .flat_map(|v| {
                vec![
                    v.vertex_indexes.0 as u32,
                    v.vertex_indexes.1 as u32,
                    v.vertex_indexes.2 as u32,
                ]
                .into_iter()
            })
            .collect()
    }

    /// A list of materials used by this mesh.
    ///
    /// # Panics
    ///
    /// When the mesh's material list, or a material in it, is not in the
    /// file. [Mesh::try_materials] gives an error instead.
    pub fn materials(&self) -> Vec<Material<'_>> {
        self.try_materials()
            .unwrap_or_else(|error| panic!("{}", error.message()))
    }

    /// A list of materials used by this mesh, or an error when its material
    /// list, or a material in it, is not in the file.
    pub fn try_materials(&self) -> Result<Vec<Material<'_>>, WldError> {
        let material_list = self
            .doc
            .get(&self.fragment.material_list_ref)
            .ok_or_else(|| WldError("Invalid material list reference".to_owned()))?;
        material_list
            .fragments
            .iter()
            .map(|fragment_ref| {
                self.doc
                    .get(fragment_ref)
                    .map(|fragment| Material {
                        doc: self.doc,
                        fragment,
                    })
                    .ok_or_else(|| WldError("Invalid material reference".to_owned()))
            })
            .collect()
    }

    /// Primitives belonging to this mesh.
    ///
    /// # Panics
    ///
    /// When the mesh's groups count more faces than it has.
    /// [Mesh::try_primitives] gives an error instead.
    pub fn primitives(&self) -> Vec<Primitive<'_>> {
        self.try_primitives()
            .unwrap_or_else(|error| panic!("{}", error.message()))
    }

    /// Primitives belonging to this mesh, or an error when its groups count
    /// more faces than it has.
    pub fn try_primitives(&self) -> Result<Vec<Primitive<'_>>, WldError> {
        let mut pos = 0;
        self.fragment
            .face_material_groups
            .iter()
            .enumerate()
            .map(|(index, (poly_count, material_idx))| {
                let count = *poly_count as usize;
                let next_pos = pos + count;
                let batch = pos..next_pos;
                pos = next_pos;
                Ok(Primitive {
                    mesh: self,
                    index,
                    fragments: self
                        .fragment
                        .faces
                        .get(batch)
                        .ok_or_else(|| WldError("Primitive fragments out of range".to_owned()))?,
                    material_idx: *material_idx as usize,
                })
            })
            .collect()
    }

    /// Animated vertices for the mesh
    pub fn animated_vertices(&self) -> Option<MeshAnimatedVertices<'_>> {
        let fragment_ref = &self.fragment.animation_ref;
        let fragment = self.doc.get(fragment_ref)?;
        let fragment = self.doc.get(&fragment.reference)?;

        Some(MeshAnimatedVertices {
            doc: self.doc,
            fragment,
        })
    }
}

#[derive(Debug)]
pub struct Primitive<'a> {
    mesh: &'a Mesh<'a>,
    index: usize,
    fragments: &'a [DmSpriteDef2FaceEntry],
    material_idx: usize,
}

impl<'a> Primitive<'a> {
    /// Indices of the positions making up this primitive. These refer to positions on the parent
    /// mesh.
    pub fn indices(&self) -> Vec<u32> {
        self.fragments
            .iter()
            .flat_map(|v| {
                vec![
                    v.vertex_indexes.0 as u32,
                    v.vertex_indexes.1 as u32,
                    v.vertex_indexes.2 as u32,
                ]
            })
            .collect()
    }

    pub fn positions(&self) -> Vec<[f32; 3]> {
        self.mesh.positions()
    }

    pub fn normals(&self) -> Vec<[f32; 3]> {
        self.mesh.normals()
    }

    pub fn texture_coordinates(&self) -> Vec<[f32; 2]> {
        self.mesh.texture_coordinates()
    }

    /// The material that this primitive uses.
    ///
    /// # Panics
    ///
    /// When the mesh's materials cannot be read, or the primitive names one
    /// past their end. [Primitive::try_material] gives an error instead.
    pub fn material(&self) -> Material<'_> {
        self.try_material()
            .unwrap_or_else(|error| panic!("{}", error.message()))
    }

    /// The material that this primitive uses, or an error when the mesh's
    /// materials cannot be read or the primitive names one past their end.
    pub fn try_material(&self) -> Result<Material<'_>, WldError> {
        self.mesh
            .try_materials()?
            .into_iter()
            .nth(self.material_idx)
            .ok_or_else(|| WldError("Primitive material out of range".to_owned()))
    }

    /// The index of this primitive in its parent mesh.
    pub fn index(&self) -> usize {
        self.index
    }
}

#[derive(Debug)]
pub struct Material<'a> {
    doc: &'a WldDoc,
    fragment: &'a MaterialDef,
}

impl<'a> Material<'a> {
    /// The name of the material
    pub fn name(&self) -> Option<&str> {
        self.doc.get_string(self.fragment.name_reference)
    }

    /// The color texture for this material.
    pub fn base_color_texture(&self) -> Option<Texture<'_>> {
        self.doc
            .get(&self.fragment.reference)
            .and_then(|texture_ref| self.doc.get(&texture_ref.reference))
            .map(|fragment| Texture {
                doc: self.doc,
                fragment,
            })
    }

    pub fn render_method(&self) -> &RenderMethod {
        &self.fragment.render_method
    }
}

#[derive(Debug)]
pub struct Texture<'a> {
    doc: &'a WldDoc,
    fragment: &'a SimpleSpriteDef,
}

impl<'a> Texture<'a> {
    /// The name of the texture
    pub fn name(&self) -> Option<&str> {
        self.doc.get_string(self.fragment.name_reference)
    }

    pub fn flags(&self) -> &SimpleSpriteDefFlags {
        &self.fragment.flags
    }

    /// The raw optional current-frame value from the file.
    ///
    /// Returns `None` when the field is absent; no frame-index interpretation
    /// or playback policy is applied.
    pub fn current_frame(&self) -> Option<u32> {
        self.fragment.current_frame
    }

    /// The raw optional sleep value from the animated sprite definition.
    ///
    /// The field is present only when both the animated and sleep flags are set.
    /// No timing units or default interval are inferred; an encoded zero is
    /// returned as `Some(0)` rather than treated as absent.
    pub fn sleep(&self) -> Option<u32> {
        self.fragment.sleep
    }

    /// The name of the source image used by this texture. Wld files in theory support multiple
    /// source images per texture but in practice only ever seem to have one.
    pub fn iter_sources(&self) -> impl Iterator<Item = String> + '_ {
        self.fragment
            .frame_references
            .iter()
            // [SimpleSpriteDef]s reference a [BmInfo]
            .map(move |r| self.doc.get(r))
            .flat_map(|image| match image {
                // The [BmInfo] itself contains a collection of filenames. In
                // practice this seems to always be just a single filename.
                Some(i) => i
                    .entries
                    .iter()
                    // These also seem to be stored in all caps. The s3d files however store
                    // filenames in lowercase. This accounts for that.
                    .map(|e| e.file_name.to_lowercase())
                    .collect::<Vec<_>>(),
                None => vec![],
            })
    }

    /// The name of the source image used by this texture. Wld files in theory support multiple
    /// source images per texture but in practice only ever seem to have one.
    pub fn source(&self) -> Option<String> {
        self.iter_sources().nth(0)
    }
}

#[derive(Debug)]
pub struct ObjectLocation<'a> {
    doc: &'a WldDoc,
    fragment: &'a Actor,
}

impl<'a> ObjectLocation<'a> {
    /// Look up a directly named model using the Actor's nonpositive string reference.
    ///
    /// Positive references are fragment indexes, which this accessor does not resolve,
    /// and return `None`. Zero retains string-table lookup behavior, as do negative
    /// references; a missing string also returns `None`.
    pub fn model_name(&self) -> Option<&str> {
        if self.fragment.actor_def_reference.0 > 0 {
            return None;
        }
        self.doc.get_string(self.fragment.actor_def_reference)
    }

    /// The world position of the object.  This must be combined with the offset of the mesh itself.
    pub fn center(&self) -> (f32, f32, f32) {
        (
            self.fragment
                .location
                .as_ref()
                .map(|l| l.x)
                .unwrap_or_default(),
            self.fragment
                .location
                .as_ref()
                .map(|l| l.z)
                .unwrap_or_default(),
            self.fragment
                .location
                .as_ref()
                .map(|l| l.y)
                .unwrap_or_default(),
        )
    }

    /// The euler rotation, degrees -360 to 0.  Note that this rotation should be applied after offseting the mesh.
    pub fn rotation(&self) -> (f32, f32, f32) {
        (
            (self
                .fragment
                .location
                .as_ref()
                .map(|l| l.rotate_y)
                .unwrap_or_default()
                / 512.0)
                * -360.0,
            (self
                .fragment
                .location
                .as_ref()
                .map(|l| l.rotate_z)
                .unwrap_or_default()
                / 512.0)
                * -360.0,
            (self
                .fragment
                .location
                .as_ref()
                .map(|l| l.rotate_x)
                .unwrap_or_default()
                / 512.0)
                * -360.0,
        )
    }

    /// The scale of the object.  Note that X and Z are always scaled the same.
    pub fn scale(&self) -> (f32, f32) {
        (
            self.fragment.bounding_radius.unwrap_or_default(),
            self.fragment.scale_factor.unwrap_or_default(),
        )
    }
}

#[derive(Debug)]
pub struct Model<'a> {
    doc: &'a WldDoc,
    fragment: &'a ActorDef,
}

impl<'a> Model<'a> {
    pub fn name(&self) -> Option<&str> {
        self.doc.get_string(self.fragment.name_reference)
    }
    /// Get the 'type' of model ("FLYCAMCALLBACK" or "SPRITECALLBACK" usually)
    pub fn type_name(&self) -> Option<&'a str> {
        self.doc.get_string(self.fragment.callback_name_reference)
    }

    // FIXME: My assumption is that there arent any models with multiple meshes, but my assumption might be wrong.
    /// Get the mesh that this model uses, if any.
    pub fn mesh(&self) -> Option<Mesh<'_>> {
        let fragment = self.get_mesh_fragment()?;
        Some(Mesh {
            doc: self.doc,
            fragment,
        })
    }

    // FIXME: I think casting the fragments to DmSpriteDef2 can be done in some better way, but this works for me at the moment.
    /// Follow the fragment reference to find the DmSpriteDef2
    fn get_mesh_fragment(&self) -> Option<&DmSpriteDef2> {
        let fragment_ref = *self.fragment.fragment_references.first()?;
        let fragment_ref: FragmentRef<DmSprite> = FragmentRef::new(fragment_ref as i32);
        let fragment = self.doc.get(&fragment_ref)?;
        self.doc.get(&fragment.reference)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use parser::WldFormat;
    use parser::test_wld::{self, Coordinates, WldBuilder, material, one_triangle, triangle};

    #[test]
    fn meshes_give_coordinates_in_texture_widths_in_both_formats() {
        for (data, expected) in [
            (
                one_triangle(
                    WldFormat::NEW_VERSION,
                    0x8000_0001,
                    Coordinates::New([(0.0, 0.0), (1.0, 0.0), (0.5, -2.25)]),
                ),
                [[0.0, 0.0], [1.0, 0.0], [0.5, -2.25]],
            ),
            (
                one_triangle(
                    WldFormat::OLD_VERSION,
                    0x8000_0001,
                    Coordinates::Old([(0, 0), (256, 0), (128, -576)]),
                ),
                [[0.0, 0.0], [1.0, 0.0], [0.5, -2.25]],
            ),
        ] {
            let wld = Wld::load(&data).unwrap();
            let meshes: Vec<_> = wld.meshes().collect();
            assert_eq!(meshes.len(), 1);
            assert_eq!(meshes[0].texture_coordinates(), expected.to_vec());
            assert_eq!(meshes[0].indices(), vec![0, 1, 2]);
            let primitives = meshes[0].primitives();
            assert_eq!(primitives.len(), 1);
            assert_eq!(primitives[0].material().name(), Some("M_MDF"));
        }
    }

    /// Reads everything the view offers, through the calls that give errors.
    fn read_all(wld: &Wld) {
        for mesh in wld.meshes() {
            let _ = (mesh.name(), mesh.center(), mesh.positions(), mesh.normals());
            let _ = (
                mesh.texture_coordinates(),
                mesh.indices(),
                mesh.collision_indices(),
            );
            let _ = mesh.try_materials();
            for primitive in mesh.try_primitives().unwrap_or_default() {
                let _ = (primitive.indices(), primitive.index());
                if let Ok(material) = primitive.try_material() {
                    let _ = material.name();
                }
            }
            if let Some(animated) = mesh.animated_vertices() {
                let _ = (animated.name(), animated.frames());
            }
        }
        for material in wld.materials() {
            let _ = (material.name(), material.render_method());
            if let Some(texture) = material.base_color_texture() {
                let _ = (texture.name(), texture.flags(), texture.source());
            }
        }
        for object in wld.objects() {
            let _ = (object.model_name(), object.center(), object.rotation());
            let _ = object.scale();
        }
        for model in wld.models() {
            let _ = (model.name(), model.type_name());
            let _ = model.mesh().map(|mesh| mesh.positions());
        }
    }

    /// Whether loading these bytes and reading all of the view panics.
    fn panics(bytes: &[u8]) -> bool {
        std::panic::catch_unwind(|| {
            if let Ok(wld) = Wld::load(bytes) {
                read_all(&wld);
            }
        })
        .is_err()
    }

    /// The old-format triangle's file, with its mesh's body changed first.
    fn triangle_with(palette: Option<i32>, change: impl FnOnce(&mut Vec<u8>)) -> Vec<u8> {
        let mut wld = WldBuilder::new(WldFormat::OLD_VERSION);
        let (m, p, t) = (
            wld.name("M_MDF"),
            wld.name("P_MP"),
            wld.name("T_DMSPRITEDEF"),
        );
        let material = wld.fragment(0x30, material(m, 0x8000_0001));
        let listed = wld.fragment(0x31, test_wld::palette(p, &[material]));
        let mut body = triangle(
            t,
            palette.unwrap_or(listed),
            Coordinates::Old([(0, 0), (256, 0), (128, -576)]),
        );
        change(&mut body);
        wld.fragment(0x36, body);
        wld.build()
    }

    /// Where the mesh body's ten counts begin; the ninth counts its mesh
    /// operations and the tenth is its scale.
    const TRIANGLE_COUNTS: usize = 76;

    #[test]
    fn no_cut_or_changed_byte_panics_the_parser_or_the_view() {
        for data in [
            one_triangle(
                WldFormat::NEW_VERSION,
                0x8000_0001,
                Coordinates::New([(0.0, 0.0), (1.0, 0.0), (0.5, -2.25)]),
            ),
            one_triangle(
                WldFormat::OLD_VERSION,
                0x8000_0001,
                Coordinates::Old([(0, 0), (256, 0), (128, -576)]),
            ),
        ] {
            assert!(!panics(&data));
            // The file cut short at every length.
            for length in 0..data.len() {
                assert!(!panics(&data[..length]), "cut to {length} bytes");
            }
            // Every byte as every other value: counts, sizes, references,
            // flags, and fragment types, so that a fragment's reader meets
            // bytes that are not its own.
            for at in 0..data.len() {
                for value in 0..=u8::MAX {
                    let mut changed = data.clone();
                    changed[at] = value;
                    assert!(!panics(&changed), "byte {at} as {value:#04x}");
                }
            }
        }
    }

    #[test]
    fn no_fragment_reader_panics_on_bytes_that_are_not_a_fragment() {
        // A small generator with a fixed start, so every run reads the same
        // bodies.
        let mut state = 0x2545_f491_4f6c_dd1d_u64;
        let mut next = move || {
            state ^= state << 13;
            state ^= state >> 7;
            state ^= state << 17;
            state
        };
        let read = |version: u32, fragment_type: u32, body: Vec<u8>, what: &str| {
            let mut wld = WldBuilder::new(version);
            wld.name("A_NAME");
            wld.unpadded_fragment(fragment_type, body);
            assert!(
                !panics(&wld.build()),
                "fragment type {fragment_type:#x}, version {version:#x}, {what}"
            );
        };
        for version in [WldFormat::OLD_VERSION, WldFormat::NEW_VERSION] {
            // Past the last type this crate reads, so unknown types are met too.
            for fragment_type in 0..=0x40 {
                // Bodies of one repeated pattern: every count as nothing, as
                // one, and as the most a field can hold.
                for length in [0, 1, 2, 3, 4, 5, 8, 12, 16, 20, 24, 32, 48, 64, 128, 256] {
                    for fill in 0..6u8 {
                        let body = (0..length)
                            .map(|at: usize| match fill {
                                0 => 0x00,
                                1 => 0xff,
                                2 => 0x01,
                                3 => at as u8,
                                4 => u8::from(at.is_multiple_of(4)),
                                _ => 0x80,
                            })
                            .collect();
                        read(
                            version,
                            fragment_type,
                            body,
                            &format!("{length} bytes of fill {fill}"),
                        );
                    }
                }
                // Bodies of mixed bytes: small values, mostly zeroes, anything.
                for body_number in 0..400 {
                    let length = (next() % 300) as usize;
                    let kind = next() % 3;
                    let body = (0..length)
                        .map(|_| {
                            let random = next();
                            match kind {
                                0 => (random % 4) as u8,
                                1 if random % 5 == 0 => (random >> 8) as u8,
                                1 => 0,
                                _ => (random >> 16) as u8,
                            }
                        })
                        .collect();
                    read(
                        version,
                        fragment_type,
                        body,
                        &format!("mixed body {body_number}"),
                    );
                }
            }
        }
    }

    #[test]
    fn data_that_cannot_be_parsed_is_an_error_in_words() {
        let error = load(b"not a wld file at all").err().unwrap();
        assert!(
            error.to_string().starts_with("failed to read wld: "),
            "{error}"
        );
        assert!(error.downcast_ref::<WldError>().is_some());
        // The words carry no dump of the file's bytes.
        let mut unknown = WldBuilder::new(WldFormat::OLD_VERSION);
        unknown.fragment(0x7f, vec![0; 64]);
        let error = Wld::load(&unknown.build()).err().unwrap();
        assert_eq!(error.message(), "fragment 0 has the unknown type 0x7f");
    }

    #[test]
    fn counts_no_file_could_hold_are_errors() {
        let most = u32::MAX.to_le_bytes();
        let none = 0u32.to_le_bytes();
        for (fragment_type, body) in [
            // A bitmap list of one more than the most a count can say.
            (0x03, [none, most].concat()),
            (0x2c, [none, none, most].concat()),
            // Vertex animation of four thousand million frames of no vertices.
            (0x2e, [none, none, none, most, none, none].concat()),
        ] {
            let mut wld = WldBuilder::new(WldFormat::OLD_VERSION);
            wld.fragment(fragment_type, body);
            assert!(
                Wld::load(&wld.build()).is_err(),
                "fragment type {fragment_type:#x}"
            );
        }
        // A mesh operation the body ends in the middle of.
        let cut = triangle_with(None, |body| {
            body[TRIANGLE_COUNTS + 16] = 1;
            body.push(7);
        });
        assert!(Wld::load(&cut).is_err());
    }

    #[test]
    fn a_mesh_whose_references_point_nowhere_gives_errors_not_panics() {
        // No material list at the mesh's reference.
        let wld = Wld::load(&triangle_with(Some(99), |_| ())).unwrap();
        let mesh = wld.meshes().next().unwrap();
        assert_eq!(
            mesh.try_materials().unwrap_err().message(),
            "Invalid material list reference"
        );
        let primitives = mesh.try_primitives().unwrap();
        assert_eq!(
            primitives[0].try_material().unwrap_err().message(),
            "Invalid material list reference"
        );

        // A list naming a material that is not in the file.
        let mut wld = WldBuilder::new(WldFormat::OLD_VERSION);
        let (p, t) = (wld.name("P_MP"), wld.name("T_DMSPRITEDEF"));
        let listed = wld.fragment(0x31, test_wld::palette(p, &[99]));
        let coordinates = Coordinates::Old([(0, 0), (256, 0), (128, -576)]);
        wld.fragment(0x36, triangle(t, listed, coordinates));
        let wld = Wld::load(&wld.build()).unwrap();
        let mesh = wld.meshes().next().unwrap();
        assert_eq!(
            mesh.try_materials().unwrap_err().message(),
            "Invalid material reference"
        );

        // A group that counts two faces where the mesh has one.
        let wld = Wld::load(&triangle_with(None, |body| {
            let groups = body.len() - 8;
            body[groups] = 2;
        }))
        .unwrap();
        let mesh = wld.meshes().next().unwrap();
        assert_eq!(
            mesh.try_primitives().unwrap_err().message(),
            "Primitive fragments out of range"
        );

        // A group that uses the sixth material of a list of one.
        let wld = Wld::load(&triangle_with(None, |body| {
            let groups = body.len() - 8;
            body[groups + 2] = 5;
        }))
        .unwrap();
        let mesh = wld.meshes().next().unwrap();
        let primitives = mesh.try_primitives().unwrap();
        assert_eq!(
            primitives[0].try_material().unwrap_err().message(),
            "Primitive material out of range"
        );
    }

    #[test]
    fn any_scale_a_file_can_hold_gives_positions() {
        // One vertex at (1, 0, 0), read at each scale.
        let at = |scale: u8| {
            let wld = Wld::load(&triangle_with(None, |body| {
                body[TRIANGLE_COUNTS + 18] = scale;
            }))
            .unwrap();
            wld.meshes().next().unwrap().positions()[1][0]
        };
        assert_eq!(at(0), 1.0);
        assert_eq!(at(3), 0.125);
        assert_eq!(at(30), 1.0 / (1u32 << 30) as f32);
        // Thirty-two and more used to overflow the shift.
        assert_eq!(at(40), 1.0 / (1u64 << 40) as f32);
        assert!(at(255) >= 0.0);
    }

    #[test]
    fn the_view_reads_a_document_that_is_already_parsed() {
        let data = one_triangle(
            WldFormat::OLD_VERSION,
            0x8000_0001,
            Coordinates::Old([(0, 0), (256, 0), (128, -576)]),
        );
        let wld = Wld::from(WldDoc::parse(&data).unwrap());
        assert_eq!(wld.meshes().count(), 1);
        assert_eq!(wld.doc().format(), WldFormat::Old);
        assert_eq!(wld.into_doc().fragment_iter::<DmSpriteDef2>().count(), 1);
    }

    #[cfg(feature = "gamedata")]
    #[test]
    fn it_builds_meshes() {
        let wld_data = &include_bytes!("../fixtures/gamedata/gfaydark.wld")[..];
        let wld = Wld::load(wld_data).unwrap();
        let meshes = wld.meshes().collect::<Vec<_>>();

        assert_eq!(meshes.len(), 1597);
        assert_eq!(meshes[0].name(), Some("R8_DMSPRITEDEF"));
        assert_eq!(meshes[0].positions().len(), 8);
        assert_eq!(meshes[0].positions()[0], [0.0625, -0.09375, -36.0625]);
        assert_eq!(meshes[0].normals().len(), 8);
        assert_eq!(meshes[0].normals()[0], [0.22834645, 0.93700784, 0.24409449]);
        assert_eq!(meshes[0].texture_coordinates().len(), 8);
        assert_eq!(meshes[0].texture_coordinates()[0], [0.30078125, 0.30078125]);
        assert_eq!(meshes[0].indices().len(), 18);
        assert_eq!(meshes[0].indices()[0], 0);
        assert_eq!(meshes[0].center(), (-2502.0, 190.0, -2432.0));
    }

    #[cfg(feature = "gamedata")]
    #[test]
    fn it_builds_materials() {
        let wld_data = &include_bytes!("../fixtures/gamedata/gfaydark.wld")[..];
        let wld = Wld::load(wld_data).unwrap();
        let materials = wld.materials().collect::<Vec<_>>();

        assert_eq!(materials.len(), 33);
        assert_eq!(materials[0].name(), Some("SGRASS_MDF"));
        assert_eq!(
            materials[0].base_color_texture().unwrap().name(),
            Some("SGRASS_SPRITE")
        );
        assert_eq!(
            materials[0].base_color_texture().unwrap().source(),
            Some("sgrass.bmp".to_string())
        )
    }
}

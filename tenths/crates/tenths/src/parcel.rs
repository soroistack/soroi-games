use bevy::asset::RenderAssetUsages;
use bevy::image::SerializedImage;
use bevy::shape::Aabb3d;
use bevy::mesh::SerializedMesh;
use bevy::prelude::*;
use serde::{Deserialize, Serialize};

#[derive(Clone, Serialize, Deserialize)]
#[serde(from = "(SerializedMesh, Option<[Vec3; 2]>)", into = "(SerializedMesh, Option<[Vec3; 2]>)")]
pub struct Sewn(pub Mesh);

impl From<Sewn> for (SerializedMesh, Option<[Vec3; 2]>) {
    fn from(sewn: Sewn) -> Self {
        let bounds = sewn.0.final_aabb.map(|b| [b.min.into(), b.max.into()]);
        (SerializedMesh::from_mesh(sewn.0), bounds)
    }
}

impl From<(SerializedMesh, Option<[Vec3; 2]>)> for Sewn {
    fn from((mesh, bounds): (SerializedMesh, Option<[Vec3; 2]>)) -> Sewn {
        let mut mesh = mesh.into_mesh();
        mesh.asset_usage = RenderAssetUsages::RENDER_WORLD;
        mesh.final_aabb = bounds.map(|[min, max]| Aabb3d { min: min.into(), max: max.into() });
        Sewn(mesh)
    }
}

#[derive(Clone, Serialize, Deserialize)]
#[serde(from = "SerializedImage", into = "SerializedImage")]
pub struct Drawn(pub Image);

impl From<Drawn> for SerializedImage {
    fn from(drawn: Drawn) -> SerializedImage {
        SerializedImage::from_image(drawn.0)
    }
}

impl From<SerializedImage> for Drawn {
    fn from(image: SerializedImage) -> Drawn {
        let mut image = image.into_image();
        image.asset_usage = RenderAssetUsages::RENDER_WORLD;
        Drawn(image)
    }
}

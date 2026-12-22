//! An image as one tar file: the image layout of the Open Container Initiative, and the file
//! `manifest.json` that older versions of Docker read instead (PKG-31).
//!
//! An image is a list of layers, which are tar files that are unpacked over each other, a
//! description of how to start it, and a manifest that names both by their SHA-256. An index names
//! the manifests for several machines.

use std::collections::BTreeMap;

use asterion_codegen_native::Machine;

use crate::build::image::name::Name;
use crate::build::image::tar::{self, Item, Kind};
use crate::build::record;
use crate::packages::lock;

const LAYER: &str = "application/vnd.oci.image.layer.v1.tar";
const CONFIG: &str = "application/vnd.oci.image.config.v1+json";
const MANIFEST: &str = "application/vnd.oci.image.manifest.v1+json";
const INDEX: &str = "application/vnd.oci.image.index.v1+json";

/// What an image is made of.
pub(super) struct Image<'build> {
    pub(super) name: &'build Name,
    /// How it is started, as JSON.
    pub(super) start: &'build str,
    /// The layer that is the same for all machines.
    pub(super) shared: Vec<u8>,
    /// The layer with the executable for each machine.
    pub(super) executables: Vec<Layer>,
}

/// A layer for one machine.
pub(super) struct Layer {
    pub(super) machine: Machine,
    pub(super) tar: Vec<u8>,
}

/// An image that was written.
pub(super) struct Written {
    pub(super) tar: Vec<u8>,
    /// The digest that registries know the image by.
    pub(super) digest: String,
    /// The digest of the image for each machine.
    pub(super) machines: Vec<Digest>,
}

/// The digest of the image for one machine.
pub(super) struct Digest {
    /// The machine as images name it, such as `linux/amd64`.
    pub(super) platform: String,
    pub(super) digest: String,
}

/// The files of the layout that are named after their SHA-256.
#[derive(Default)]
struct Blobs {
    contents: BTreeMap<String, Vec<u8>>,
}

/// A content that JSON refers to.
struct Blob {
    kind: &'static str,
    sha256: String,
    size: usize,
}

impl Blobs {
    fn add(&mut self, kind: &'static str, content: Vec<u8>) -> Blob {
        let (sha256, size) = (lock::hash(&content), content.len());
        self.contents.insert(sha256.clone(), content);
        Blob { kind, sha256, size }
    }
}

impl Blob {
    fn digest(&self) -> String {
        format!("sha256:{}", self.sha256)
    }

    fn path(&self) -> String {
        format!("blobs/sha256/{}", self.sha256)
    }

    /// The reference to it as JSON, with `more` keys.
    fn reference(&self, more: &str) -> String {
        format!(
            "{{\"mediaType\":{},\"digest\":{},\"size\":{}{more}}}",
            record::text(self.kind),
            record::text(&self.digest()),
            self.size
        )
    }
}

/// The name that images have for the kind of processor of a machine.
fn architecture(machine: Machine) -> &'static str {
    match machine {
        Machine::X64 => "amd64",
        Machine::Arm64 => "arm64",
    }
}

/// The names of the machines as images know them, such as `linux/amd64`.
pub(super) fn platform(machine: Machine) -> String {
    format!("linux/{}", architecture(machine))
}

/// The image for one machine.
struct ForMachine {
    machine: Machine,
    config: Blob,
    layers: Vec<Blob>,
    manifest: Blob,
}

impl ForMachine {
    /// The key that says in a reference which machine it is for.
    fn platform(&self) -> String {
        let architecture = record::text(architecture(self.machine));
        format!(",\"platform\":{{\"architecture\":{architecture},\"os\":\"linux\"}}")
    }
}

/// Writes an image.
pub(super) fn written(image: Image<'_>) -> Written {
    let mut blobs = Blobs::default();
    let mut machines = Vec::new();
    for layer in image.executables {
        machines.push(for_machine(&mut blobs, image.start, &image.shared, layer));
    }
    let name = format!(
        ",\"annotations\":{{\"io.containerd.image.name\":{},\
         \"org.opencontainers.image.ref.name\":{}}}",
        record::text(&image.name.full()),
        record::text(&image.name.tag)
    );
    let (digest, entry) = match machines.as_slice() {
        [only] => {
            let more = format!("{}{name}", only.platform());
            (only.manifest.digest(), only.manifest.reference(&more))
        }
        several => {
            let index = blobs.add(INDEX, index(&manifests(several)).into_bytes());
            (index.digest(), index.reference(&name))
        }
    };
    let docker = machines.first().map(|first| for_docker(first, image.name));
    let digests = machines.iter().map(|machine| Digest {
        platform: platform(machine.machine),
        digest: machine.manifest.digest(),
    });
    let machines = digests.collect();
    let file = |path: &str, content: Vec<u8>| Item {
        path: path.to_owned(),
        kind: Kind::File(content),
    };
    let mut files = vec![
        file("index.json", index(&entry).into_bytes()),
        file(
            "manifest.json",
            docker.map_or_else(Vec::new, String::into_bytes),
        ),
        file("oci-layout", b"{\"imageLayoutVersion\":\"1.0.0\"}".to_vec()),
    ];
    let contents = blobs.contents.into_iter();
    files
        .extend(contents.map(|(sha256, content)| file(&format!("blobs/sha256/{sha256}"), content)));
    Written {
        tar: tar::written(files),
        digest,
        machines,
    }
}

/// Adds the image for one machine to `blobs`. `start` says how it is started, and `shared` is its
/// lower layer.
fn for_machine(blobs: &mut Blobs, start: &str, shared: &[u8], layer: Layer) -> ForMachine {
    let Layer { machine, tar } = layer;
    let layers = vec![blobs.add(LAYER, shared.to_vec()), blobs.add(LAYER, tar)];
    let digests: Vec<_> = layers.iter().map(Blob::digest).collect();
    // The time is fixed, so that the same program gives the same image.
    let config = format!(
        "{{\"architecture\":{},\"config\":{start},\"created\":\"1970-01-01T00:00:00Z\",\
         \"os\":\"linux\",\"rootfs\":{{\"type\":\"layers\",\"diff_ids\":{}}}}}",
        record::text(architecture(machine)),
        record::list(&digests)
    );
    let config = blobs.add(CONFIG, config.into_bytes());
    let references: Vec<_> = layers.iter().map(|layer| layer.reference("")).collect();
    let manifest = format!(
        "{{\"schemaVersion\":2,\"mediaType\":{},\"config\":{},\"layers\":[{}]}}",
        record::text(MANIFEST),
        config.reference(""),
        references.join(",")
    );
    let manifest = blobs.add(MANIFEST, manifest.into_bytes());
    ForMachine {
        machine,
        config,
        layers,
        manifest,
    }
}

/// The references to the manifests of `machines`.
fn manifests(machines: &[ForMachine]) -> String {
    let references = machines
        .iter()
        .map(|machine| machine.manifest.reference(&machine.platform()));
    references.collect::<Vec<_>>().join(",")
}

fn index(manifests: &str) -> String {
    format!(
        "{{\"schemaVersion\":2,\"mediaType\":{},\"manifests\":[{manifests}]}}",
        record::text(INDEX)
    )
}

/// The file `manifest.json`, as `docker save` writes it. It has room for one machine.
fn for_docker(image: &ForMachine, name: &Name) -> String {
    let layers: Vec<_> = image.layers.iter().map(Blob::path).collect();
    format!(
        "[{{\"Config\":{},\"RepoTags\":[{}],\"Layers\":{}}}]",
        record::text(&image.config.path()),
        record::text(&name.to_string()),
        record::list(&layers)
    )
}

#[cfg(test)]
mod tests {
    use asterion_codegen_native::Machine;

    use super::{Image, Layer, written};
    use crate::build::image::name::Name;
    use crate::packages::lock;

    // [PKG-31]
    #[test]
    fn an_image_for_two_machines_has_an_index_and_shares_a_layer() {
        let name = Name::new("shop", "1.0.0".to_owned()).unwrap();
        let layer = |machine, text: &str| Layer {
            machine,
            tar: text.as_bytes().to_vec(),
        };
        let image = written(Image {
            name: &name,
            start: "{}",
            shared: b"shared".to_vec(),
            executables: vec![layer(Machine::X64, "x64"), layer(Machine::Arm64, "arm64")],
        });
        let platforms: Vec<_> = image.machines.iter().map(|one| &*one.platform).collect();
        assert_eq!(platforms, ["linux/amd64", "linux/arm64"]);
        let tar = String::from_utf8(image.tar).unwrap();
        for part in ["shared", "x64", "arm64"] {
            let hash = lock::hash(part.as_bytes());
            assert_eq!(tar.matches(&format!("blobs/sha256/{hash}\0")).count(), 1);
        }
        for one in &image.machines {
            assert_ne!(one.digest, image.digest);
            let (_, digest) = one.digest.split_once(':').unwrap();
            assert!(tar.contains(&format!("blobs/sha256/{digest}\0")));
        }
        assert_eq!(
            tar.matches("\"os\":\"linux\"").count(),
            4,
            "in the two configs and in the index"
        );
    }
}

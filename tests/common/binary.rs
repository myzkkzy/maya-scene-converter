//! Builds small `.mb` scenes in memory (the chunks are described in
//! `src/mb/`), because no binary scene is in the repository (ADR 0012).

/// Marks the last edge of a face in the `MESH` data.
pub const FACE_END: u32 = 0x4000_0000;

/// A `FOR8` data chunk: tag, 4 unused bytes, 64-bit size, data and padding.
pub fn chunk(tag: &[u8; 4], data: &[u8]) -> Vec<u8> {
    let mut out = tag.to_vec();
    out.extend([0; 4]);
    out.extend((data.len() as u64).to_be_bytes());
    out.extend(data);
    out.resize(out.len().next_multiple_of(8), 0);
    out
}

/// A `FOR8` group with form type `form`.
pub fn group(form: &[u8; 4], children: &[Vec<u8>]) -> Vec<u8> {
    let mut data = form.to_vec();
    data.extend(children.concat());
    let mut out = b"FOR8".to_vec();
    out.extend([0; 4]);
    out.extend((data.len() as u64).to_be_bytes());
    out.extend(data);
    out
}

pub fn words(values: &[u32]) -> Vec<u8> {
    values.iter().flat_map(|v| v.to_be_bytes()).collect()
}

pub fn doubles(values: &[f64]) -> Vec<u8> {
    values.iter().flat_map(|v| v.to_be_bytes()).collect()
}

/// `createNode`: the first chunk of a node.
pub fn create(name: &str, parent: Option<&str>) -> Vec<u8> {
    let mut data = vec![if parent.is_some() { 0 } else { 0x80 }];
    for s in [Some(name), parent].into_iter().flatten() {
        data.extend(s.as_bytes());
        data.push(0);
    }
    chunk(b"CREA", &data)
}

/// `setAttr`: an attribute chunk without a size.
pub fn attr(tag: &[u8; 4], name: &str, values: &[u8]) -> Vec<u8> {
    chunk(tag, &[name.as_bytes(), b"\0\0", values].concat())
}

/// `connectAttr`, with `-na` when `next`.
pub fn connect(source: &str, destination: &str, next: bool) -> Vec<u8> {
    let data = [
        &[u8::from(next)],
        source.as_bytes(),
        b"\0",
        destination.as_bytes(),
        b"\0",
    ];
    group(b"CONN", &[chunk(b"CWFL", &data.concat())])
}

/// The `MESH` data of a square whose face has the edge words `face`.
pub fn square(face: &[u32]) -> Vec<u8> {
    let floats = [0f32, 0., 0., 1., 0., 0., 1., 0., -1., 0., 0., -1.];
    let mut data = words(&[12]);
    data.extend(floats.iter().flat_map(|v| v.to_be_bytes()));
    data.extend(words(&[8, 0, 1, 1, 2, 2, 3, 3, 0]));
    data.extend(words(&[face.len() as u32]));
    data.extend(words(face));
    data.extend(words(&[0, 0]));
    data
}

/// A transform with one mesh; `mesh` is its `MESH` data.
pub fn mesh_scene(mesh: &[u8]) -> Vec<u8> {
    let nodes = [
        group(b"XFRM", &[create("q", None)]),
        group(
            b"DMSH",
            &[create("qShape", Some("q")), attr(b"MESH", "i", mesh)],
        ),
    ];
    group(b"Maya", &nodes)
}

/// A square with a material, skinned to two joints.
pub fn skinned_scene() -> Vec<u8> {
    let identity: Vec<f64> = (0..16).map(|i| f64::from(i % 5 == 0)).collect();
    // For each point: the number of weights, then influence and weight.
    let weights: Vec<u8> = (0..4u32)
        .flat_map(|point| {
            [
                words(&[2, 0]),
                doubles(&[f64::from(point) / 4.0]),
                words(&[1]),
                doubles(&[1.0 - f64::from(point) / 4.0]),
            ]
            .concat()
        })
        .collect();
    let mesh = square(&[0, 1, 2, 3 | FACE_END]);
    let connections = [
        connect("a.wm", "skin.ma[0]", false),
        connect("b.wm", "skin.ma[1]", false),
        connect("qShapeOrig.w", "skin.ip[0].ig", false),
        connect("skin.og[0]", "qShape.i", false),
        connect("red.oc", "redSG.ss", false),
        connect("qShape.iog", "redSG.dsm", true),
    ];
    let nodes = [
        group(
            b"XFRM",
            &[
                create("q", None),
                attr(b"DBL3", "t", &doubles(&[1.0, 2.0, 3.0])),
            ],
        ),
        group(b"DMSH", &[create("qShape", Some("q"))]),
        group(
            b"DMSH",
            &[
                create("qShapeOrig", Some("q")),
                attr(b"DBLE", "io", &doubles(&[1.0])),
                attr(b"MESH", "i", &mesh),
            ],
        ),
        group(b"JOIN", &[create("a", None)]),
        group(
            b"JOIN",
            &[
                create("b", Some("a")),
                attr(b"DBL3", "t", &doubles(&[0.0, 2.0, 0.0])),
            ],
        ),
        group(
            b"FSCL",
            &[
                create("skin", None),
                attr(b"DBLE", "wl[0:3].w", &weights),
                attr(b"MATR", "pm[0]", &doubles(&identity)),
            ],
        ),
        group(
            b"RLAM",
            &[
                create("red", None),
                attr(b"FLT3", "c", &words(&[1f32.to_bits(), 0, 0])),
            ],
        ),
        group(b"SHAD", &[create("redSG", None)]),
        group(b"CONS", &connections),
    ];
    group(b"Maya", &nodes)
}

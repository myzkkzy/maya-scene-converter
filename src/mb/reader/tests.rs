use super::*;
use crate::mb::iff::Width;
use crate::mb::iff::tests::Build::{self, Data, Group};

fn be32(values: &[u32]) -> Vec<u8> {
    values.iter().flat_map(|v| v.to_be_bytes()).collect()
}

fn f32s(values: &[f32]) -> Vec<u8> {
    values.iter().flat_map(|v| v.to_be_bytes()).collect()
}

fn f64s(values: &[f64]) -> Vec<u8> {
    values.iter().flat_map(|v| v.to_be_bytes()).collect()
}

/// An attribute chunk: name, flag byte, optional size, values.
fn attr(tag: &'static [u8; 4], name: &str, flag: u8, size: Option<u32>, values: &[u8]) -> Build {
    let mut data = name.as_bytes().to_vec();
    data.push(0);
    data.push(flag);
    if let Some(size) = size {
        data.extend(size.to_be_bytes());
    }
    data.extend(values);
    Data(tag, data)
}

fn crea(flags: u8, name: &str, parent: Option<&str>) -> Build {
    let mut data = vec![flags];
    data.extend(name.as_bytes());
    data.push(0);
    if let Some(parent) = parent {
        data.extend(parent.as_bytes());
        data.push(0);
    }
    data.extend([0xAA; 16]);
    Data(b"CREA", data)
}

/// The unit cube's mesh data as Maya 2020 saves it (vertices, edges, faces
/// with UVs), from the public sample rig.anim.mb.
pub(crate) fn cube_mesh() -> Vec<u8> {
    const H: u32 = 0x8000_0000;
    const E: u32 = 0xE000_0000;
    let mut d = be32(&[24]);
    #[rustfmt::skip]
    d.extend(f32s(&[
        -0.5, -0.5, 0.5,  0.5, -0.5, 0.5,  -0.5, 0.5, 0.5,  0.5, 0.5, 0.5,
        -0.5, 0.5, -0.5,  0.5, 0.5, -0.5,  -0.5, -0.5, -0.5,  0.5, -0.5, -0.5,
    ]));
    d.extend(be32(&[24]));
    #[rustfmt::skip]
    d.extend(be32(&[
        H, 1, H | 2, 3, H | 4, 5, H | 6, 7, H, 2, H | 1, 3,
        H | 2, 4, H | 3, 5, H | 4, 6, H | 5, 7, H | 6, 0, H | 7, 1,
    ]));
    d.extend(be32(&[24]));
    #[rustfmt::skip]
    d.extend(be32(&[
        0, 5, H | 1, E | 4,
        1, 7, H | 2, E | 6,
        2, 9, H | 3, E | 8,
        3, 11, H, E | 10,
        H | 11, H | 9, H | 7, E | 5,
        10, 4, 6, 0x6000_0000 | 8,
    ]));
    d.extend(be32(&[0, 1, 0]));
    d.extend(b"map1\0");
    d.extend(be32(&[28]));
    #[rustfmt::skip]
    d.extend(f32s(&[
        0.375, 0.0, 0.625, 0.0, 0.375, 0.25, 0.625, 0.25, 0.375, 0.5, 0.625, 0.5,
        0.375, 0.75, 0.625, 0.75, 0.375, 1.0, 0.625, 1.0, 0.875, 0.0, 0.875, 0.25,
        0.125, 0.0, 0.125, 0.25,
    ]));
    d.extend(be32(&[24]));
    #[rustfmt::skip]
    d.extend(be32(&[
        0, 1, 3, 2, 2, 3, 5, 4, 4, 5, 7, 6, 6, 7, 9, 8, 1, 10, 11, 3, 12, 0, 2, 13,
    ]));
    d.extend(be32(&[0; 5]));
    d
}

/// A small scene: a transform with a cube mesh under it, assigned to the
/// default shading group, in centimeters and degrees.
pub(crate) fn cube_scene() -> Vec<u8> {
    let mesh_attr = {
        let mut a = b"o\0 ".to_vec();
        a.extend(cube_mesh());
        a
    };
    Group(
        b"FOR_",
        b"Maya",
        vec![
            Group(
                b"FOR_",
                b"HEAD",
                vec![
                    Data(b"VERS", b"2020\0".to_vec()),
                    Data(b"LUNI", b"cm\0".to_vec()),
                    Data(b"TUNI", b"film\0".to_vec()),
                    Data(b"AUNI", b"deg\0".to_vec()),
                    Data(b"FINF", b"product\0Maya 2020\0".to_vec()),
                ],
            ),
            Group(
                b"FOR_",
                b"XFRM",
                vec![
                    crea(0x8c, "cube", None),
                    attr(b"DBL3", "t", 0x20, None, &f64s(&[1.0, 2.0, 3.0])),
                    attr(b"FLGS", "tx", 0x25, None, &[]),
                ],
            ),
            Group(
                b"FOR_",
                b"DMSH",
                vec![
                    crea(0x04, "cubeShape", Some("cube")),
                    Data(b"MESH", mesh_attr),
                ],
            ),
            Group(
                b"FOR_",
                b"SLCT",
                vec![
                    Data(b"SLCT", b":time1\0".to_vec()),
                    attr(b"DBLE", "o", 0x20, None, &f64s(&[1.0])),
                ],
            ),
            Group(
                b"LIS_",
                b"CONS",
                vec![Group(
                    b"FOR_",
                    b"CONN",
                    vec![Data(
                        b"CWFL",
                        b"\x01cubeShape.iog\0:initialShadingGroup.dsm\0".to_vec(),
                    )],
                )],
            ),
        ],
    )
    .bytes(Width::Eight)
}

fn statements(bytes: Vec<u8>) -> Converted {
    let doc = crate::mb::parse(bytes).unwrap();
    to_statements(&doc)
}

fn commands(converted: &Converted) -> Vec<&Command> {
    converted.statements.iter().map(|s| &s.command).collect()
}

fn bare(values: &[&str]) -> Vec<Value> {
    values.iter().map(|v| Value::Bare(v.to_string())).collect()
}

#[test]
fn crea_has_flags_name_parent_and_uuid() {
    let parse = |b: Build| match b {
        Data(_, data) => parse_crea(&data),
        Group(..) => unreachable!(),
    };
    assert_eq!(
        parse(crea(0x8d, "persp", None)),
        Some(Crea {
            name: "persp".into(),
            parent: None,
            shared: true,
        })
    );
    assert_eq!(
        parse(crea(0x04, "perspShape", Some("persp"))),
        Some(Crea {
            name: "perspShape".into(),
            parent: Some("persp".into()),
            shared: false,
        })
    );
    // Before Maya 2016: no UUID.
    assert_eq!(
        parse_crea(b"\x0cjoint2\0joint1\0"),
        Some(Crea {
            name: "joint2".into(),
            parent: Some("joint1".into()),
            shared: false,
        })
    );
    assert_eq!(parse_crea(b"\x80\0"), None);
}

#[test]
fn scene_becomes_ma_commands() {
    let converted = statements(cube_scene());
    assert!(converted.warnings.is_empty(), "{:?}", converted.warnings);
    let commands = commands(&converted);
    assert_eq!(
        commands[0],
        &Command::CurrentUnit {
            linear: Some("cm".into()),
            angle: Some("deg".into()),
            time: Some("film".into()),
        }
    );
    assert_eq!(
        commands[1],
        &Command::FileInfo {
            key: "product".into(),
            value: "Maya 2020".into(),
        }
    );
    assert_eq!(
        commands[2],
        &Command::CreateNode {
            node_type: "transform".into(),
            name: Some("cube".into()),
            parent: None,
            shared: false,
        }
    );
    assert_eq!(
        commands[3],
        &Command::SetAttr(SetAttr {
            attr: ".t".into(),
            size: None,
            flags: Vec::new(),
            data: AttrData::Tuple {
                ty: "double3".into(),
                values: vec![1.0, 2.0, 3.0],
            },
        })
    );
    // FLGS without a size: nothing to set.
    assert_eq!(
        commands[4],
        &Command::CreateNode {
            node_type: "mesh".into(),
            name: Some("cubeShape".into()),
            parent: Some("cube".into()),
            shared: false,
        }
    );
    let mesh_attrs: Vec<&str> = commands[5..9]
        .iter()
        .map(|c| match c {
            Command::SetAttr(s) => s.attr.as_str(),
            other => panic!("{other:?}"),
        })
        .collect();
    assert_eq!(
        mesh_attrs,
        [".vt[0:7]", ".ed[0:11]", ".fc[0:5]", ".uvst[0].uvsn"]
    );
    let last = commands.len() - 1;
    assert_eq!(
        commands[last - 2],
        &Command::Select {
            names: vec![":time1".into()],
            flags: vec![("ne".into(), Vec::new())],
        }
    );
    assert_eq!(
        commands[last],
        &Command::ConnectAttr {
            source: "cubeShape.iog".into(),
            destination: ":initialShadingGroup.dsm".into(),
            next_available: true,
            flags: Vec::new(),
        }
    );
    // Statements carry the chunk offsets.
    assert!(converted.statements[2].line > 0);
}

#[test]
fn cube_mesh_data_is_read() {
    let read = mesh::read(&cube_mesh()).unwrap();
    assert!(read.unread.is_none(), "{:?}", read.unread);
    let data: Vec<&AttrData> = read.commands.iter().map(|c| &c.data).collect();
    let AttrData::Values(vt) = data[0] else {
        panic!("{:?}", data[0])
    };
    assert_eq!(vt.len(), 24);
    assert_eq!(vt[..3], bare(&["-0.5", "-0.5", "0.5"]));
    let AttrData::Values(ed) = data[1] else {
        panic!("{:?}", data[1])
    };
    // Edges (start, end, smooth): all hard.
    assert_eq!(ed[..6], bare(&["0", "1", "0", "2", "3", "0"]));
    let AttrData::Raw { ty, values } = data[2] else {
        panic!("{:?}", data[2])
    };
    assert_eq!(ty, "polyFaces");
    // The first face as Maya 2020 writes the default cube in a .ma file.
    assert_eq!(
        values[..13],
        bare(&[
            "f", "4", "0", "5", "-2", "-5", "mu", "0", "4", "0", "1", "3", "2"
        ])
    );
    assert_eq!(values.iter().filter(|v| v.as_str() == "f").count(), 6);
    assert_eq!(data[3], &AttrData::String("map1".into()));
    let AttrData::Tuple { ty, values } = data[4] else {
        panic!("{:?}", data[4])
    };
    assert_eq!((ty.as_str(), values.len()), ("float2", 28));
}

#[test]
fn unread_mesh_parts_are_reported() {
    let mut data = cube_mesh();
    let n = data.len();
    data[n - 1] = 3;
    let read = mesh::read(&data).unwrap();
    assert!(
        read.unread
            .as_deref()
            .unwrap()
            .contains("bytes after the UV sets"),
        "{:?}",
        read.unread
    );
    assert!(mesh::read(&data[..40]).is_err());
}

#[test]
fn attribute_values_by_chunk_type() {
    let node = |attrs: Vec<Build>| {
        let mut children = vec![crea(0x80, "n", None)];
        children.extend(attrs);
        Group(b"FOR_", b"Maya", vec![Group(b"FOR_", b"SCRP", children)]).bytes(Width::Eight)
    };
    let converted = statements(node(vec![
        attr(b"DBLE", "v", 0x24, None, &f64s(&[0.0])),
        attr(b"FLGS", "lnk", 0x28, Some(2), &[]),
        attr(
            b"FLT2",
            "uv[0:1]",
            0x20,
            None,
            &f32s(&[0.5, 1.0, 0.25, 0.0]),
        ),
        attr(b"STR ", "b", 0x20, None, b"playbackOptions -min 1\0"),
        attr(
            b"STR#",
            "names",
            0x20,
            None,
            &[be32(&[2]), b"a\0bc\0".to_vec()].concat(),
        ),
        attr(b"I32#", "ids", 0x20, None, &be32(&[0, 1, 1])),
        attr(b"MATR", "pm[0]", 0x20, None, &f64s(&[1.0; 16])),
        attr(b"CMPD", "covm[0]", 0x20, None, &f64s(&[0.0, 1.0, 1.0])),
    ]));
    assert!(converted.warnings.is_empty(), "{:?}", converted.warnings);
    let sets: Vec<(&str, Option<usize>, &AttrData)> = commands(&converted)
        .into_iter()
        .filter_map(|c| match c {
            Command::SetAttr(s) => Some((s.attr.as_str(), s.size, &s.data)),
            _ => None,
        })
        .collect();
    assert_eq!(
        sets,
        vec![
            (".v", None, &AttrData::Values(bare(&["0"]))),
            (".lnk", Some(2), &AttrData::Values(Vec::new())),
            (
                ".uv[0:1]",
                None,
                &AttrData::Tuple {
                    ty: "float2".into(),
                    values: vec![0.5, 1.0, 0.25, 0.0],
                }
            ),
            (
                ".b",
                None,
                &AttrData::String("playbackOptions -min 1".into())
            ),
            (
                ".names",
                None,
                &AttrData::StringArray(vec!["a".into(), "bc".into()])
            ),
            (
                ".ids",
                None,
                &AttrData::NumericArray {
                    ty: "Int32Array".into(),
                    values: vec![0.0, 1.0, 1.0],
                }
            ),
            (".pm[0]", None, &AttrData::Matrix([1.0; 16])),
            (".covm[0]", None, &AttrData::Values(bare(&["0", "1", "1"]))),
        ]
    );
}

#[test]
fn skin_weights_are_sparse() {
    // Two vertices: (joint 0: 0.25, joint 1: 0.75) and (joint 1: 1).
    let mut values = be32(&[2, 0]);
    values.extend(f64s(&[0.25]));
    values.extend(be32(&[1]));
    values.extend(f64s(&[0.75]));
    values.extend(be32(&[1, 1]));
    values.extend(f64s(&[1.0]));
    let bytes = Group(
        b"FOR_",
        b"Maya",
        vec![Group(
            b"FOR_",
            b"FSCL",
            vec![
                crea(0x80, "skinCluster1", None),
                attr(b"DBLE", "wl[0:1].w", 0x00, None, &values),
            ],
        )],
    )
    .bytes(Width::Eight);
    let converted = statements(bytes);
    let sets: Vec<(&str, &AttrData)> = commands(&converted)
        .into_iter()
        .filter_map(|c| match c {
            Command::SetAttr(s) => Some((s.attr.as_str(), &s.data)),
            _ => None,
        })
        .collect();
    let v = |s: &str| AttrData::Values(bare(&[s]));
    assert_eq!(
        sets,
        vec![
            (".wl[0].w[0]", &v("0.25")),
            (".wl[0].w[1]", &v("0.75")),
            (".wl[1].w[1]", &v("1")),
        ]
    );
}

#[test]
fn what_is_not_read_is_one_warning_per_kind() {
    let mut nodes: Vec<Build> = ["mystery1", "mystery2"]
        .into_iter()
        .map(|name| Group(b"FOR_", b"ZZZZ", vec![crea(0x80, name, None)]))
        .collect();
    nodes.push(Group(
        b"FOR_",
        b"XFRM",
        vec![
            crea(0x8c, "a", None),
            Data(b"ATTR", b"aBOL\0".to_vec()),
            Data(b"ATTR", b"aBOL\0".to_vec()),
            attr(b"QQQQ", "x[0]", 0x20, None, &[1]),
            attr(b"QQQQ", "x[1]", 0x20, None, &[1]),
            attr(b"QQQQ", "y", 0x20, None, &[1]),
            attr(b"DBL3", "t", 0x20, None, &[1, 2]),
            attr(b"DBL3", "s", 0x20, None, &f64s(&[2.0, 2.0, 2.0])),
        ],
    ));
    let converted = statements(Group(b"FOR_", b"Maya", nodes).bytes(Width::Eight));
    let w = &converted.warnings;
    assert_eq!(w.len(), 4, "{w:?}");
    let without_offset: Vec<&str> = w
        .iter()
        .map(|w| w.split("; first").next().unwrap())
        .collect();
    for expected in [
        "2 nodes of unknown type ZZZZ kept without a type: mystery1, mystery2",
        "2 ATTR chunks not read (added attributes)",
        "3 QQQQ chunks not read (attribute values of an unknown type): .x[], .y",
        "1 DBL3 chunks skipped (unexpected data): .t",
    ] {
        assert!(without_offset.contains(&expected), "{expected}: {w:?}");
    }
    // The rest of the scene is still read.
    let commands = commands(&converted);
    assert!(commands.contains(&&Command::CreateNode {
        node_type: "mb:ZZZZ".into(),
        name: Some("mystery1".into()),
        parent: None,
        shared: false,
    }));
    assert!(
        commands
            .iter()
            .any(|c| matches!(c, Command::SetAttr(s) if s.attr == ".s"))
    );
}

#[test]
fn long_name_lists_are_cut() {
    let nodes = (0..10)
        .map(|i| Group(b"FOR_", b"ZZZZ", vec![crea(0x80, &format!("n{i}"), None)]))
        .collect();
    let converted = statements(Group(b"FOR_", b"Maya", nodes).bytes(Width::Eight));
    assert_eq!(
        converted.warnings,
        ["10 nodes of unknown type ZZZZ kept without a type: \
          n0, n1, n2, n3, n4, n5, n6, n7 and 2 more; first at offset 0x14"]
    );
}

/// Damaged files never stop the conversion with a panic: every byte of the
/// cube scene is changed in turn.
#[test]
fn damaged_bytes_do_not_panic() {
    let good = cube_scene();
    for i in 0..good.len() {
        for change in [0x00, 0x7f, 0xff] {
            let mut bytes = good.clone();
            bytes[i] = change;
            let Ok(doc) = crate::mb::parse(bytes) else {
                continue;
            };
            let built = crate::scene::from_mb(&doc);
            let mut warnings = Vec::new();
            crate::build::dag::build_hierarchy(&built.graph, &mut warnings);
            crate::build::mesh::build_meshes(&built.graph, &mut warnings);
        }
    }
}

#[test]
fn relationships_are_read() {
    let mut data = b"link\0:lightLinker1\0".to_vec();
    data.extend(be32(&[2]));
    data.extend(b":initialShadingGroup.message\0:defaultLightSet.message\0");
    assert_eq!(
        parse_rela(&data),
        Some(Command::Relationship {
            kind: "link".into(),
            args: vec![
                ":lightLinker1".into(),
                ":initialShadingGroup.message".into(),
                ":defaultLightSet.message".into(),
            ],
        })
    );
}

#[test]
fn node_type_codes_are_unique() {
    let mut codes: Vec<_> = NODE_TYPES.iter().map(|(c, _)| c).collect();
    codes.sort();
    codes.dedup();
    assert_eq!(codes.len(), NODE_TYPES.len());
    assert_eq!(node_type(Tag(*b"FSCL")), Some("skinCluster"));
    assert_eq!(node_type(Tag(*b"ZZZZ")), None);
}

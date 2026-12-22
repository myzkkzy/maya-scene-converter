//! Turns lexer statements into typed [`Command`]s.

use super::command::{AttrData, Command, Flag, SetAttr, Statement, Value};
use super::lexer::{RawStatement, TokenKind};
use crate::error::{Error, Result, excerpt};

/// Parses `raw` statements. Unknown commands and flags are skipped with a
/// warning; malformed known commands are errors.
pub fn parse_statements(
    raw: Vec<RawStatement>,
    warnings: &mut Vec<String>,
) -> Result<Vec<Statement>> {
    let mut out = Vec::with_capacity(raw.len());
    for statement in raw {
        let line = statement.line;
        if let Some(command) = parse_command(statement, warnings)? {
            out.push(Statement { line, command });
        }
    }
    Ok(out)
}

/// A flag's names (short first, used as its key) and argument count.
struct FlagSpec {
    names: &'static [&'static str],
    args: usize,
}

const fn f(names: &'static [&'static str], args: usize) -> FlagSpec {
    FlagSpec { names, args }
}

const REQUIRES: &[FlagSpec] = &[f(&["nodeType"], 1), f(&["dataType"], 1)];
const CURRENT_UNIT: &[FlagSpec] = &[
    f(&["l", "linear"], 1),
    f(&["a", "angle"], 1),
    f(&["t", "time"], 1),
    f(&["ua", "updateAnimation"], 1),
    f(&["f", "fullName"], 0),
];
const FILE_INFO: &[FlagSpec] = &[f(&["rm", "remove"], 1)];
const FILE: &[FlagSpec] = &[
    f(&["r", "reference"], 0),
    f(&["rdi", "referenceDepthInfo"], 1),
    f(&["ns", "namespace"], 1),
    f(&["rfn", "referenceNode"], 1),
    f(&["op", "options"], 1),
    f(&["typ", "type"], 1),
    f(&["dr", "deferReference"], 1),
    f(&["shd", "sharedNodes"], 1),
    f(&["rpr", "renamingPrefix"], 1),
    f(&["mnc", "mergeNamespacesOnClash"], 1),
    f(&["gl", "groupLocator"], 0),
    f(&["gr", "groupReference"], 0),
    f(&["dns", "defaultNamespace"], 0),
    f(&["iv", "ignoreVersion"], 0),
];
const CREATE_NODE: &[FlagSpec] = &[
    f(&["n", "name"], 1),
    f(&["p", "parent"], 1),
    f(&["s", "shared"], 0),
    f(&["ss", "skipSelect"], 0),
];
const RENAME: &[FlagSpec] = &[f(&["uid", "uuid"], 1), f(&["is", "ignoreShape"], 0)];
const SET_ATTR: &[FlagSpec] = &[
    f(&["s", "size"], 1),
    f(&["type", "typ"], 1),
    f(&["k", "keyable"], 1),
    f(&["l", "lock"], 1),
    f(&["cb", "channelBox"], 1),
    f(&["ca", "caching"], 1),
    f(&["ch", "capacityHint"], 1),
    f(&["av", "alteredValue"], 0),
    f(&["c", "clamp"], 0),
];
/// addAttr has many flags; most take one argument, these take none.
const ADD_ATTR: &[FlagSpec] = &[
    f(&["m", "multi"], 0),
    f(&["uac", "usedAsColor"], 0),
    f(&["uaf", "usedAsFilename"], 0),
    f(&["xn", "exists"], 0),
];
const CONNECT_ATTR: &[FlagSpec] = &[
    f(&["na", "nextAvailable"], 0),
    f(&["f", "force"], 0),
    f(&["l", "lock"], 1),
    f(&["rd", "referenceDest"], 1),
];
const PARENT: &[FlagSpec] = &[
    f(&["s", "shape"], 0),
    f(&["nc", "noConnections"], 0),
    f(&["r", "relative"], 0),
    f(&["a", "absolute"], 0),
    f(&["add", "addObject"], 0),
    f(&["w", "world"], 0),
    f(&["rm", "removeObject"], 0),
    f(&["nis", "noInvScale"], 0),
];
const SELECT: &[FlagSpec] = &[
    f(&["ne", "noExpand"], 0),
    f(&["r", "replace"], 0),
    f(&["add"], 0),
    f(&["af", "addFirst"], 0),
    f(&["d", "deselect"], 0),
    f(&["cl", "clear"], 0),
    f(&["hi", "hierarchy"], 0),
    f(&["all"], 0),
    f(&["tgl", "toggle"], 0),
    f(&["vis", "visible"], 0),
];
const NO_FLAGS: &[FlagSpec] = &[];

fn parse_command(raw: RawStatement, warnings: &mut Vec<String>) -> Result<Option<Command>> {
    let line = raw.line;
    let err = |message: String| Error::Parse { line, message };
    let (spec, unknown_arity) = match raw.name.as_str() {
        "requires" => (REQUIRES, 0),
        "currentUnit" => (CURRENT_UNIT, 0),
        "fileInfo" => (FILE_INFO, 0),
        "file" => (FILE, 0),
        "createNode" => (CREATE_NODE, 0),
        "rename" => (RENAME, 0),
        "setAttr" => (SET_ATTR, 0),
        "addAttr" => (ADD_ATTR, 1),
        "connectAttr" => (CONNECT_ATTR, 0),
        "parent" => (PARENT, 0),
        "select" => (SELECT, 0),
        "relationship" => (NO_FLAGS, 0),
        other => {
            warnings.push(format!(
                "line {line}: skipped unsupported command `{}`",
                excerpt(other)
            ));
            return Ok(None);
        }
    };
    let name = raw.name.clone();
    let Args { flags, positional } = split_args(raw, spec, unknown_arity, warnings)?;

    let command = match name.as_str() {
        "requires" => {
            let [plugin, version] = exactly::<2>(&positional).map_err(err)?;
            Command::Requires {
                plugin: plugin.as_str().into(),
                version: version.as_str().into(),
                node_types: all_strings(&flags, "nodeType"),
                data_types: all_strings(&flags, "dataType"),
            }
        }
        "currentUnit" => Command::CurrentUnit {
            linear: flag_string(&flags, "l"),
            angle: flag_string(&flags, "a"),
            time: flag_string(&flags, "t"),
        },
        "fileInfo" => {
            let [key, value] = exactly::<2>(&positional).map_err(err)?;
            Command::FileInfo {
                key: key.as_str().into(),
                value: value.as_str().into(),
            }
        }
        "file" => {
            let path = positional
                .last()
                .ok_or_else(|| err("`file` needs a path".into()))?;
            Command::File {
                path: path.as_str().into(),
                reference: has(&flags, "r"),
                flags,
            }
        }
        "createNode" => {
            let [node_type] = exactly::<1>(&positional).map_err(err)?;
            Command::CreateNode {
                node_type: node_type.as_str().into(),
                name: flag_string(&flags, "n"),
                parent: flag_string(&flags, "p"),
                shared: has(&flags, "s"),
            }
        }
        "rename" => {
            let (from, to) = match positional.as_slice() {
                [] => (None, None),
                [to] => (None, Some(to.as_str().into())),
                [from, to] => (Some(from.as_str().into()), Some(to.as_str().into())),
                _ => return Err(err("`rename` takes at most two names".into())),
            };
            Command::Rename {
                uid: flag_string(&flags, "uid"),
                from,
                to,
            }
        }
        "setAttr" => Command::SetAttr(set_attr(flags, positional).map_err(err)?),
        "addAttr" => Command::AddAttr { flags },
        "connectAttr" => {
            let [source, destination] = exactly::<2>(&positional).map_err(err)?;
            Command::ConnectAttr {
                source: source.as_str().into(),
                destination: destination.as_str().into(),
                next_available: has(&flags, "na"),
                flags,
            }
        }
        "parent" => {
            let mut names: Vec<String> = positional.iter().map(|v| v.as_str().into()).collect();
            let parent = if has(&flags, "w") {
                None
            } else {
                if names.len() < 2 {
                    return Err(err("`parent` needs a child and a parent".into()));
                }
                names.pop()
            };
            Command::Parent {
                children: names,
                parent,
                flags,
            }
        }
        "select" => Command::Select {
            names: positional.iter().map(|v| v.as_str().into()).collect(),
            flags,
        },
        "relationship" => {
            let mut args = positional.iter().map(|v| v.as_str().to_string());
            let kind = args
                .next()
                .ok_or_else(|| err("`relationship` needs a kind".into()))?;
            Command::Relationship {
                kind,
                args: args.collect(),
            }
        }
        _ => unreachable!("handled above"),
    };
    Ok(Some(command))
}

struct Args {
    flags: Vec<Flag>,
    positional: Vec<Value>,
}

/// Separates flags (with their arguments) from positional values.
///
/// A bare token is a flag when it is `-` followed by a letter, except `-inf`,
/// `-nan` and `-nan(ind)`. Unknown flags get `unknown_arity` arguments, and a warning
/// unless the command's flags are not listed individually (`addAttr`).
fn split_args(
    raw: RawStatement,
    spec: &[FlagSpec],
    unknown_arity: usize,
    warnings: &mut Vec<String>,
) -> Result<Args> {
    let line = raw.line;
    let warn_unknown = raw.name != "addAttr";
    let mut flags = Vec::new();
    let mut positional = Vec::new();
    let mut tokens = raw.args.into_iter();
    while let Some(token) = tokens.next() {
        let text = match token.kind {
            TokenKind::Str(s) => {
                positional.push(Value::Str(s));
                continue;
            }
            TokenKind::Bare(s) => s,
        };
        let Some(flag) = flag_name(&text) else {
            positional.push(Value::Bare(text));
            continue;
        };
        let (key, args) = match spec.iter().find(|s| s.names.contains(&flag)) {
            Some(s) => (s.names[0], s.args),
            None => {
                if warn_unknown {
                    warnings.push(format!(
                        "line {line}: unknown flag `-{}` for `{}`",
                        excerpt(flag),
                        raw.name
                    ));
                }
                (flag, unknown_arity)
            }
        };
        let mut values = Vec::with_capacity(args);
        for _ in 0..args {
            let token = tokens.next().ok_or_else(|| Error::Parse {
                line,
                message: format!("flag `-{flag}` of `{}` needs a value", raw.name),
            })?;
            values.push(match token.kind {
                TokenKind::Bare(s) => Value::Bare(s),
                TokenKind::Str(s) => Value::Str(s),
            });
        }
        flags.push((key.to_string(), values));
    }
    Ok(Args { flags, positional })
}

fn flag_name(text: &str) -> Option<&str> {
    let name = text.strip_prefix('-')?;
    let first = name.chars().next()?;
    let is_number_word = ["inf", "infinity", "nan"]
        .iter()
        .any(|w| name.eq_ignore_ascii_case(w))
        || name
            .get(..4)
            .is_some_and(|s| s.eq_ignore_ascii_case("nan("));
    (first.is_ascii_alphabetic() && !is_number_word).then_some(name)
}

fn has(flags: &[Flag], key: &str) -> bool {
    flags.iter().any(|(k, _)| k == key)
}

/// The last value of a one-argument flag.
fn flag_string(flags: &[Flag], key: &str) -> Option<String> {
    flags
        .iter()
        .rev()
        .find(|(k, _)| k == key)
        .and_then(|(_, v)| v.first())
        .map(|v| v.as_str().to_string())
}

fn all_strings(flags: &[Flag], key: &str) -> Vec<String> {
    flags
        .iter()
        .filter(|(k, _)| k == key)
        .filter_map(|(_, v)| v.first())
        .map(|v| v.as_str().to_string())
        .collect()
}

fn exactly<const N: usize>(values: &[Value]) -> std::result::Result<[&Value; N], String> {
    let refs: Vec<&Value> = values.iter().collect();
    refs.try_into()
        .map_err(|v: Vec<&Value>| format!("expected {N} arguments, found {}", v.len()))
}

fn set_attr(mut flags: Vec<Flag>, positional: Vec<Value>) -> std::result::Result<SetAttr, String> {
    let mut positional = positional.into_iter();
    let attr = match positional.next() {
        Some(Value::Str(s)) => s,
        Some(Value::Bare(s)) => {
            return Err(format!(
                "expected a quoted attribute name, found `{}`",
                excerpt(&s)
            ));
        }
        None => return Err("`setAttr` needs an attribute".into()),
    };
    let values: Vec<Value> = positional.collect();

    let size = match take_flag(&mut flags, "s") {
        None => None,
        Some(v) => Some(
            v.as_i64()
                .and_then(|n| usize::try_from(n).ok())
                .ok_or_else(|| format!("invalid -s value `{}`", v.as_str()))?,
        ),
    };
    let data = match take_flag(&mut flags, "type") {
        None => AttrData::Values(values),
        Some(ty) => typed_data(ty.as_str(), values)?,
    };
    Ok(SetAttr {
        attr,
        size,
        flags,
        data,
    })
}

/// Parses `rest`, a `setAttr` command without its name and attribute
/// (` -type "double3" 1 2 3`), as reference edits hold it.
pub(crate) fn set_attr_from(rest: &str) -> Result<SetAttr> {
    let raw = super::lexer::statements(&format!("setAttr \".x\" {rest};"))?;
    match parse_statements(raw, &mut Vec::new())?.pop() {
        Some(Statement {
            command: Command::SetAttr(set),
            ..
        }) => Ok(set),
        _ => Err(Error::Parse {
            line: 1,
            message: format!("bad setAttr value {rest:?}"),
        }),
    }
}

/// Removes a one-argument flag and returns its last value.
fn take_flag(flags: &mut Vec<Flag>, key: &str) -> Option<Value> {
    let mut found = None;
    flags.retain_mut(|(k, v)| {
        if k == key {
            found = v.pop();
            false
        } else {
            true
        }
    });
    found
}

fn typed_data(ty: &str, values: Vec<Value>) -> std::result::Result<AttrData, String> {
    let tuple_width = match ty {
        "double2" | "float2" | "long2" | "short2" => Some(2),
        "double3" | "float3" | "long3" | "short3" => Some(3),
        "double4" => Some(4),
        _ => None,
    };
    if let Some(width) = tuple_width {
        let values = numbers(ty, &values)?;
        if values.is_empty() || values.len() % width != 0 {
            return Err(format!(
                "`{ty}` needs a multiple of {width} values, found {}",
                values.len()
            ));
        }
        return Ok(AttrData::Tuple {
            ty: ty.into(),
            values,
        });
    }
    let array_width = match ty {
        "doubleArray" | "floatArray" | "Int32Array" | "Int64Array" => Some(1),
        "vectorArray" => Some(3),
        "pointArray" => Some(4),
        _ => None,
    };
    if let Some(width) = array_width {
        let (count, rest) = counted(ty, &values)?;
        let values = numbers(ty, rest)?;
        if values.len() != count * width {
            return Err(format!(
                "`{ty}` declares {count} elements but has {} values",
                values.len()
            ));
        }
        return Ok(AttrData::NumericArray {
            ty: ty.into(),
            values,
        });
    }
    match ty {
        "string" => match values.as_slice() {
            [Value::Str(s)] => Ok(AttrData::String(s.clone())),
            _ => Err(format!(
                "`string` needs one quoted value, found {}",
                values.len()
            )),
        },
        "stringArray" | "componentList" => {
            let (count, rest) = counted(ty, &values)?;
            if rest.len() != count {
                return Err(format!(
                    "`{ty}` declares {count} elements but has {}",
                    rest.len()
                ));
            }
            let strings = rest.iter().map(|v| v.as_str().to_string()).collect();
            Ok(if ty == "stringArray" {
                AttrData::StringArray(strings)
            } else {
                AttrData::ComponentList(strings)
            })
        }
        "matrix" if values.len() == 16 => {
            let numbers = numbers(ty, &values)?;
            let mut m = [0.0; 16];
            m.copy_from_slice(&numbers);
            Ok(AttrData::Matrix(m))
        }
        _ => Ok(AttrData::Raw {
            ty: ty.into(),
            values,
        }),
    }
}

/// Splits `count values...` and checks the count is a non-negative integer.
fn counted<'v>(ty: &str, values: &'v [Value]) -> std::result::Result<(usize, &'v [Value]), String> {
    let (first, rest) = values
        .split_first()
        .ok_or_else(|| format!("`{ty}` needs an element count"))?;
    let count = first
        .as_i64()
        .and_then(|n| usize::try_from(n).ok())
        .ok_or_else(|| format!("`{ty}` has an invalid element count `{}`", first.as_str()))?;
    Ok((count, rest))
}

fn numbers(ty: &str, values: &[Value]) -> std::result::Result<Vec<f64>, String> {
    values
        .iter()
        .map(|v| {
            v.as_f64()
                .ok_or_else(|| format!("`{ty}` expects numbers, found `{}`", excerpt(v.as_str())))
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ma::lexer;

    fn parse(text: &str) -> (Vec<Statement>, Vec<String>) {
        let mut warnings = Vec::new();
        let statements = parse_statements(lexer::statements(text).unwrap(), &mut warnings).unwrap();
        (statements, warnings)
    }

    fn one(text: &str) -> Command {
        let (mut s, w) = parse(text);
        assert!(w.is_empty(), "unexpected warnings: {w:?}");
        assert_eq!(s.len(), 1);
        s.remove(0).command
    }

    fn parse_err(text: &str) -> Error {
        let mut warnings = Vec::new();
        parse_statements(lexer::statements(text).unwrap(), &mut warnings).unwrap_err()
    }

    fn set_attr(text: &str) -> SetAttr {
        match one(text) {
            Command::SetAttr(s) => s,
            other => panic!("not setAttr: {other:?}"),
        }
    }

    #[test]
    fn requires_with_node_types() {
        assert_eq!(
            one(r#"requires -nodeType "aiOptions" -nodeType "aiAOVDriver" "mtoa" "5.5.0";"#),
            Command::Requires {
                plugin: "mtoa".into(),
                version: "5.5.0".into(),
                node_types: vec!["aiOptions".into(), "aiAOVDriver".into()],
                data_types: vec![],
            }
        );
        assert!(matches!(
            one(r#"requires maya "2026";"#),
            Command::Requires { ref plugin, .. } if plugin == "maya"
        ));
    }

    #[test]
    fn current_unit_and_file_info() {
        assert_eq!(
            one("currentUnit -l centimeter -a degree -t ntsc;"),
            Command::CurrentUnit {
                linear: Some("centimeter".into()),
                angle: Some("degree".into()),
                time: Some("ntsc".into()),
            }
        );
        assert_eq!(
            one(r#"fileInfo "product" "Maya 2026";"#),
            Command::FileInfo {
                key: "product".into(),
                value: "Maya 2026".into()
            }
        );
    }

    #[test]
    fn file_reference() {
        let c = one(
            r#"file -r -ns "char" -dr 1 -rfn "charRN" -op "v=0;" -typ "mayaAscii" "C:/a/char.ma";"#,
        );
        let Command::File {
            path,
            reference,
            flags,
        } = c
        else {
            panic!()
        };
        assert_eq!(path, "C:/a/char.ma");
        assert!(reference);
        assert_eq!(flag_string(&flags, "ns").as_deref(), Some("char"));
        assert_eq!(flag_string(&flags, "rfn").as_deref(), Some("charRN"));
    }

    #[test]
    fn create_node_and_rename() {
        assert_eq!(
            one(r#"createNode mesh -n "pCube1Shape" -p "pCube1";"#),
            Command::CreateNode {
                node_type: "mesh".into(),
                name: Some("pCube1Shape".into()),
                parent: Some("pCube1".into()),
                shared: false,
            }
        );
        assert!(matches!(
            one(r#"createNode script -s -n "uiConfigurationScriptNode";"#),
            Command::CreateNode { shared: true, .. }
        ));
        assert_eq!(
            one(r#"rename -uid "0A9F0E50-40CA-7784-E960-C5BC887E9EE4";"#),
            Command::Rename {
                uid: Some("0A9F0E50-40CA-7784-E960-C5BC887E9EE4".into()),
                from: None,
                to: None,
            }
        );
    }

    #[test]
    fn set_attr_untyped_and_flags() {
        let s = set_attr(r#"setAttr -k off ".v" no;"#);
        assert_eq!(s.attr, ".v");
        assert_eq!(s.flags, vec![("k".into(), vec![Value::Bare("off".into())])]);
        assert_eq!(s.data, AttrData::Values(vec![Value::Bare("no".into())]));
        let s = set_attr(r#"setAttr -s 4 ".iog[0].og";"#);
        assert_eq!(s.size, Some(4));
        assert_eq!(s.data, AttrData::Values(vec![]));
    }

    #[test]
    fn set_attr_type_after_the_attribute() {
        let s = set_attr(r#"setAttr -s 2 ".uvst[0].uvsp[0:1]" -type "float2" 0.375 0 -0.5 1e-05;"#);
        assert_eq!(s.size, Some(2));
        assert_eq!(
            s.data,
            AttrData::Tuple {
                ty: "float2".into(),
                values: vec![0.375, 0.0, -0.5, 1e-05]
            }
        );
    }

    #[test]
    fn set_attr_strings_matrix_and_arrays() {
        assert_eq!(
            set_attr(r#"setAttr ".cuvs" -type "string" "map1";"#).data,
            AttrData::String("map1".into())
        );
        assert_eq!(
            set_attr(r#"setAttr ".a" -type "stringArray" 2 "x" "y";"#).data,
            AttrData::StringArray(vec!["x".into(), "y".into()])
        );
        assert_eq!(
            set_attr(r#"setAttr ".ics" -type "componentList" 2 "f[0:3]" "vtx[1]";"#).data,
            AttrData::ComponentList(vec!["f[0:3]".into(), "vtx[1]".into()])
        );
        let m = set_attr(r#"setAttr ".wm" -type "matrix" 1 0 0 0 0 1 0 0 0 0 1 0 1 2 3 1;"#);
        let AttrData::Matrix(m) = m.data else {
            panic!()
        };
        assert_eq!(m[12..15], [1.0, 2.0, 3.0]);
        assert_eq!(
            set_attr(r#"setAttr ".i" -type "Int32Array" 3 1 2 3;"#).data,
            AttrData::NumericArray {
                ty: "Int32Array".into(),
                values: vec![1.0, 2.0, 3.0]
            }
        );
        assert!(matches!(
            set_attr(r#"setAttr ".p" -type "pointArray" 1 0 1 2 1;"#).data,
            AttrData::NumericArray { ref values, .. } if values.len() == 4
        ));
    }

    #[test]
    fn set_attr_keeps_other_types_raw() {
        let s = set_attr(
            "setAttr -s 2 -ch 8 \".fc[0:1]\" -type \"polyFaces\"\n\t\tf 4 0 5 -2 -5\n\t\tmu 0 4 0 1 3 2;",
        );
        let AttrData::Raw { ty, values } = s.data else {
            panic!()
        };
        assert_eq!(ty, "polyFaces");
        // f 4 0 5 -2 -5 (6 values) + mu 0 4 0 1 3 2 (7 values)
        assert_eq!(values.len(), 13);
        assert_eq!(values[4], Value::Bare("-2".into()));
        assert!(matches!(
            set_attr(r#"setAttr ".cd" -type "dataPolyComponent" Index_Data Edge 0 ;"#).data,
            AttrData::Raw { .. }
        ));
    }

    #[test]
    fn negative_infinity_is_a_value_not_a_flag() {
        assert_eq!(
            set_attr(r#"setAttr ".x" -inf;"#).data,
            AttrData::Values(vec![Value::Bare("-inf".into())])
        );
    }

    #[test]
    fn add_attr_keeps_flags() {
        let Command::AddAttr { flags } = one(
            r#"addAttr -is true -ci true -h true -k true -sn "liw" -ln "lockInfluenceWeights" -min 0 -max 1 -at "bool";"#,
        ) else {
            panic!()
        };
        assert_eq!(
            flag_string(&flags, "ln").as_deref(),
            Some("lockInfluenceWeights")
        );
        assert_eq!(flag_string(&flags, "at").as_deref(), Some("bool"));
        let Command::AddAttr { flags } = one(r#"addAttr -ci true -m -sn "x" -at "double";"#) else {
            panic!()
        };
        assert_eq!(flags[1], ("m".into(), vec![]));
    }

    #[test]
    fn connect_parent_select_relationship() {
        assert_eq!(
            one(r#"connectAttr "pCube1Shape.iog" ":initialShadingGroup.dsm" -na;"#),
            Command::ConnectAttr {
                source: "pCube1Shape.iog".into(),
                destination: ":initialShadingGroup.dsm".into(),
                next_available: true,
                flags: vec![("na".into(), vec![])],
            }
        );
        assert!(matches!(
            one(r#"parent -s -nc -r "a" "b" "grp";"#),
            Command::Parent { ref children, parent: Some(ref p), .. } if children.len() == 2 && p == "grp"
        ));
        assert!(matches!(
            one(r#"parent -w "a";"#),
            Command::Parent { parent: None, .. }
        ));
        assert_eq!(
            one("select -ne :time1;"),
            Command::Select {
                names: vec![":time1".into()],
                flags: vec![("ne".into(), vec![])],
            }
        );
        assert_eq!(
            one(r#"relationship "link" ":lightLinker1" ":initialShadingGroup.message";"#),
            Command::Relationship {
                kind: "link".into(),
                args: vec![
                    ":lightLinker1".into(),
                    ":initialShadingGroup.message".into()
                ],
            }
        );
    }

    #[test]
    fn unknown_commands_and_flags_are_warnings() {
        let (s, w) = parse("lockNode -l 1 ;\ncreateNode transform -zz -n \"a\";");
        assert_eq!(s.len(), 1);
        assert_eq!(w.len(), 2, "{w:?}");
        assert!(w[0].starts_with("line 1:") && w[0].contains("lockNode"));
        assert!(w[1].starts_with("line 2:") && w[1].contains("-zz"));
    }

    #[test]
    fn malformed_commands_are_errors_with_lines() {
        let e = parse_err("requires maya \"2026\";\nconnectAttr \"a.b\";");
        assert!(matches!(e, Error::Parse { line: 2, .. }), "{e}");
        let e = parse_err("setAttr \".x\" -type \"double3\" 1 2;");
        assert!(matches!(e, Error::Parse { line: 1, .. }), "{e}");
        let e = parse_err("setAttr \".x\" -type \"Int32Array\" 3 1 2;");
        assert!(e.to_string().contains("declares 3"), "{e}");
        let e = parse_err("\n\ncreateNode mesh -n;");
        assert!(matches!(e, Error::Parse { line: 3, .. }), "{e}");
    }
}

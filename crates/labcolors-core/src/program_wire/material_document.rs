//! LCMF ties one byte coordinate to an ordinary V3 graph before instantiation.

use super::*;
use crate::appearance::OpacityInputId;
use crate::composition::AdmittedOpacityV1;
use crate::observation::ObservedOpacitiesV1;
use crate::program::wire::MAX_SECTION_ENTRIES_V1;
use crate::shared::Shared;
use ProgramRuntimeErrorV1 as Error;

pub(super) const MAGIC: &[u8; 4] = b"LCMF";
const DIRECTIONS: u32 = 1;
const ENDPOINTS: u32 = 2;
const DIRECT: u32 = 1;
const COMPLEMENT: u32 = 2;

/// Opens a native-authored graph with the same portable document as the other SDKs.
/// The regular decoder validates port membership, order and the supported graph.
pub fn compile_color_program_with_byte_material(
    graph: &[u8],
    bindings: &[(u32, ProgramByteOpacityV1)],
) -> Result<CompiledProgramV1, ProgramRuntimeErrorV1> {
    if bindings.is_empty() || bindings.len() > MAX_SECTION_ENTRIES_V1 as usize {
        return Err(Error::MaterialFieldBindings);
    }
    let endpoints = bindings
        .iter()
        .any(|(_, path)| matches!(path, ProgramByteOpacityV1::Range(_)));
    let (version, entry_size) = if endpoints {
        (ENDPOINTS, 20)
    } else {
        (DIRECTIONS, 8)
    };
    let mut document = Vec::new();
    let bytes = (12 + entry_size * bindings.len())
        .checked_add(graph.len())
        .ok_or(Error::ResourceExhausted)?;
    document
        .try_reserve_exact(bytes)
        .map_err(|_| Error::ResourceExhausted)?;
    document.extend_from_slice(MAGIC);
    document.extend_from_slice(&version.to_le_bytes());
    document.extend_from_slice(&(bindings.len() as u32).to_le_bytes());
    for &(port, path) in bindings {
        document.extend_from_slice(&port.to_le_bytes());
        if endpoints {
            document.extend_from_slice(&path.opacity(0).to_le_bytes());
            document.extend_from_slice(&path.opacity(255).to_le_bytes());
        } else {
            let tag = match path {
                ProgramByteOpacityV1::Direct => DIRECT,
                ProgramByteOpacityV1::Complement => COMPLEMENT,
                ProgramByteOpacityV1::Range(_) => {
                    unreachable!("bounded path selected endpoint encoding")
                }
            };
            document.extend_from_slice(&tag.to_le_bytes());
        }
    }
    document.extend_from_slice(graph);
    super::compile_program_wire_owned(document)
}

#[derive(Clone)]
pub(super) struct BoundField {
    ports: Shared<[(OpacityInputId, ProgramByteOpacityV1)]>,
    pub(super) graph_start: usize,
}

pub(super) struct Refusal {
    pub(super) reason: Error,
    location: Option<(&'static str, usize)>,
}

impl From<Error> for Refusal {
    fn from(reason: Error) -> Self {
        Self {
            reason,
            location: None,
        }
    }
}

impl Refusal {
    fn at(reason: Error, section: &'static str, offset: usize) -> Self {
        Self {
            reason,
            location: Some((section, offset)),
        }
    }

    pub(super) fn checked(self) -> ProgramWireCheckErrorV1 {
        use ProgramWireCheckErrorV1 as Check;
        match self.reason {
            Error::ResourceExhausted => Check::ResourceExhausted,
            Error::InternalInvariant => Check::InternalInvariant,
            _ => match self.location {
                Some((section, offset)) => Check::Wire { section, offset },
                None => Check::Compile,
            },
        }
    }
}

pub(super) fn compile(
    bytes: &[u8],
    compile_graph: impl FnOnce(crate::program::DraftV1) -> Result<CompiledProgramV1, Error>,
) -> Result<CompiledProgramV1, Refusal> {
    let header = bytes
        .get(..12)
        .ok_or_else(|| Refusal::at(Error::Wire, "header", 0))?;
    let version = u32::from_le_bytes(header[4..8].try_into().expect("checked header"));
    let entry_size = match version {
        DIRECTIONS => 8,
        ENDPOINTS => 20,
        _ => {
            return Err(Refusal::at(
                Error::MaterialFieldVersion,
                "material-field-version",
                4,
            ));
        }
    };
    let invalid_binding = |offset| {
        Refusal::at(
            Error::MaterialFieldBindings,
            "material-field-bindings",
            offset,
        )
    };
    let count = u32::from_le_bytes(header[8..12].try_into().expect("checked header"));
    if !(1..=MAX_SECTION_ENTRIES_V1).contains(&count) {
        return Err(invalid_binding(8));
    }
    let (bindings, graph) = bytes[12..]
        .split_at_checked(count as usize * entry_size)
        .ok_or_else(|| invalid_binding(8))?;
    let graph_start = 12 + bindings.len();
    if !graph.starts_with(b"LCPW\x03\x00") {
        return Err(Refusal::at(Error::Wire, "header", graph_start));
    }
    let draft = decode_program_wire(graph).map_err(|error| {
        let (section, offset) = section_name(&error);
        Refusal::at(runtime_wire_error(error), section, graph_start + offset)
    })?;
    let mut compiled = compile_graph(draft)?;
    let schema = compiled.owner.material_ports();
    let mut ports = Vec::new();
    ports
        .try_reserve_exact(count as usize)
        .map_err(|_| Error::ResourceExhausted)?;
    for (index, entry) in bindings.chunks_exact(entry_size).enumerate() {
        let offset = 12 + index * entry_size;
        let id = u32::from_le_bytes(entry[..4].try_into().expect("complete binding"));
        if ports
            .last()
            .is_some_and(|(last, _): &(OpacityInputId, _)| last.value() >= id)
        {
            return Err(invalid_binding(offset));
        }
        let path = if version == DIRECTIONS {
            match u32::from_le_bytes(entry[4..].try_into().expect("complete binding")) {
                DIRECT => ProgramByteOpacityV1::Direct,
                COMPLEMENT => ProgramByteOpacityV1::Complement,
                _ => return Err(invalid_binding(offset + 4)),
            }
        } else {
            let endpoint = |start| {
                let alpha = f64::from_le_bytes(
                    entry[start..start + 8]
                        .try_into()
                        .expect("complete endpoint"),
                );
                if alpha.is_sign_negative() || !(0.0..=1.0).contains(&alpha) {
                    return Err(invalid_binding(offset + start));
                }
                Ok(alpha)
            };
            ProgramByteOpacityV1::range(endpoint(4)?, endpoint(12)?).expect("validated endpoints")
        };
        let index = schema
            .binary_search_by_key(&id, |port| port.value())
            .map_err(|_| Error::MaterialFieldPort)?;
        ports.push((schema[index], path));
    }
    if version == ENDPOINTS
        && !ports
            .iter()
            .any(|(_, path)| matches!(path, ProgramByteOpacityV1::Range(_)))
    {
        return Err(invalid_binding(12));
    }
    if !compiled
        .owner
        .accepts_material_coordinate(|port| varies(&ports, port))
    {
        return Err(Error::UnsupportedMaterialField.into());
    }
    compiled
        .owner
        .bind_material_coordinate_identity(bindings, version == ENDPOINTS)
        .map_err(|_| Error::InternalInvariant)?;
    compiled.material_field = Some(Box::new(BoundField {
        ports: ports.into(),
        graph_start,
    }));
    Ok(compiled)
}

fn varies(ports: &[(OpacityInputId, ProgramByteOpacityV1)], port: OpacityInputId) -> bool {
    ports
        .binary_search_by_key(&port, |entry| entry.0)
        .is_ok_and(|index| ports[index].1.varies())
}

impl BoundField {
    pub(super) fn varies(&self, port: OpacityInputId) -> bool {
        varies(&self.ports, port)
    }
    /// Each remaining port needs one observed scalar. The compiler decides
    /// whether spatial and material marginals suffice for all factors.
    pub(super) fn observe(
        &self,
        schema: &[OpacityInputId],
        scalars: &[(u32, f64)],
        separate_surfaces: bool,
    ) -> Result<ObservedOpacitiesV1, Error> {
        if scalars.len() != schema.len() - self.ports.len() {
            return Err(Error::Update);
        }
        let mut initial = Vec::new();
        initial
            .try_reserve_exact(schema.len())
            .map_err(|_| Error::ResourceExhausted)?;
        let mut varying = self.ports.iter().peekable();
        let mut scalars = scalars.iter();
        for port in schema {
            let value = if let Some(&(_, direction)) = varying.next_if(|entry| entry.0 == *port) {
                direction.value(0)
            } else {
                let &(id, value) = scalars.next().ok_or(Error::Update)?;
                if id != port.value() {
                    return Err(Error::Update);
                }
                AdmittedOpacityV1::new(value).map_err(|_| Error::Update)?
            };
            initial.push(value);
        }
        Ok(ObservedOpacitiesV1::Coordinate {
            separate_surfaces,
            initial: initial.into(),
            ports: self.ports.clone(),
        })
    }
}

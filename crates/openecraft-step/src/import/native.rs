use super::*;
use monstertruck_io::step::load::{
    convert::StepCompressedTrimmedShell,
    step_p21::{
        self,
        ast::{EntityInstance, Name, Parameter, Record},
        tables::EntityTable,
    },
    ItemDefinedTransformationHolder, Table,
};
use std::collections::{BTreeMap, HashSet};

mod color;

struct PaintedShell {
    geometry: StepCompressedTrimmedShell,
    colors: Vec<Option<[u8; 3]>>,
}

struct Source<'a> {
    records: BTreeMap<u64, Vec<&'a Record>>,
}

fn list(p: &Parameter) -> &[Parameter] {
    match p {
        Parameter::List(v) => v,
        _ => &[],
    }
}
fn reference(p: &Parameter) -> Option<u64> {
    match p {
        Parameter::Ref(Name::Entity(id)) => Some(*id),
        _ => None,
    }
}
fn string(p: &Parameter) -> Option<&str> {
    match p {
        Parameter::String(v) | Parameter::Enumeration(v) => Some(v),
        _ => None,
    }
}
fn number(p: &Parameter) -> Option<f64> {
    match p {
        Parameter::Real(v) => Some(*v),
        Parameter::Integer(v) => Some(*v as f64),
        Parameter::Typed { parameter, .. } => number(parameter),
        _ => None,
    }
}

impl<'a> Source<'a> {
    fn new(entities: impl Iterator<Item = &'a EntityInstance>) -> Self {
        let records = entities
            .map(|e| match e {
                EntityInstance::Simple { id, record } => (*id, vec![record]),
                EntityInstance::Complex { id, subsuper } => (*id, subsuper.0.iter().collect()),
            })
            .collect();
        Self { records }
    }
    fn part(&self, id: u64, kind: &str) -> Option<&[Parameter]> {
        self.records
            .get(&id)?
            .iter()
            .find(|r| r.name == kind)
            .map(|r| list(&r.parameter))
    }
    fn all<'s>(&'s self, kind: &'s str) -> impl Iterator<Item = (u64, &'s [Parameter])> + 's {
        self.records
            .keys()
            .filter_map(move |&id| self.part(id, kind).map(|p| (id, p)))
    }
    fn representation(&self, id: u64) -> Option<&[Parameter]> {
        self.records
            .get(&id)?
            .iter()
            .find(|r| r.name == "SHAPE_REPRESENTATION" || r.name.ends_with("_SHAPE_REPRESENTATION"))
            .map(|r| list(&r.parameter))
    }
    fn items(&self, rep: u64) -> Vec<u64> {
        self.representation(rep)
            .and_then(|p| p.get(1))
            .map_or_else(Vec::new, |p| list(p).iter().filter_map(reference).collect())
    }
    fn shape_items(&self, rep: u64) -> Vec<u64> {
        let mut pending = vec![rep];
        let mut seen = HashSet::new();
        let mut items = Vec::new();
        while let Some(rep) = pending.pop() {
            if !seen.insert(rep) {
                continue;
            }
            items.extend(self.items(rep));
            for (id, p) in self.all("SHAPE_REPRESENTATION_RELATIONSHIP") {
                if self
                    .part(id, "REPRESENTATION_RELATIONSHIP_WITH_TRANSFORMATION")
                    .is_some()
                {
                    continue;
                }
                if let [_, _, a, b, ..] = p {
                    if reference(a) == Some(rep) {
                        pending.extend(reference(b));
                    }
                    if reference(b) == Some(rep) {
                        pending.extend(reference(a));
                    }
                }
            }
        }
        items.sort_unstable();
        items.dedup();
        items
    }
    fn unit(&self, id: u64, active: &mut HashSet<u64>) -> Result<f64, String> {
        if active.len() >= 64 || !active.insert(id) {
            return Err("cyclic STEP length unit".into());
        }
        let result = if let Some(p) = self.part(id, "SI_UNIT") {
            if p.get(1).and_then(string) != Some("METRE") {
                return Err("unsupported STEP length unit".into());
            }
            let prefix = match p.first() {
                Some(Parameter::NotProvided) => 1.0,
                Some(Parameter::Enumeration(prefix)) if prefix == "EXA" => 1e18,
                Some(Parameter::Enumeration(prefix)) if prefix == "PETA" => 1e15,
                Some(Parameter::Enumeration(prefix)) if prefix == "TERA" => 1e12,
                Some(Parameter::Enumeration(prefix)) if prefix == "GIGA" => 1e9,
                Some(Parameter::Enumeration(prefix)) if prefix == "MEGA" => 1e6,
                Some(Parameter::Enumeration(prefix)) if prefix == "KILO" => 1e3,
                Some(Parameter::Enumeration(prefix)) if prefix == "HECTO" => 1e2,
                Some(Parameter::Enumeration(prefix)) if prefix == "DECA" => 1e1,
                Some(Parameter::Enumeration(prefix)) if prefix == "DECI" => 1e-1,
                Some(Parameter::Enumeration(prefix)) if prefix == "CENTI" => 1e-2,
                Some(Parameter::Enumeration(prefix)) if prefix == "MILLI" => 1e-3,
                Some(Parameter::Enumeration(prefix)) if prefix == "MICRO" => 1e-6,
                Some(Parameter::Enumeration(prefix)) if prefix == "NANO" => 1e-9,
                Some(Parameter::Enumeration(prefix)) if prefix == "PICO" => 1e-12,
                Some(Parameter::Enumeration(prefix)) if prefix == "FEMTO" => 1e-15,
                Some(Parameter::Enumeration(prefix)) if prefix == "ATTO" => 1e-18,
                _ => return Err("unsupported STEP SI prefix".into()),
            };
            prefix * 1000.0
        } else if let Some(factor) = self
            .part(id, "CONVERSION_BASED_UNIT")
            .and_then(|p| p.get(1))
            .and_then(reference)
        {
            let p = self
                .part(factor, "LENGTH_MEASURE_WITH_UNIT")
                .or_else(|| self.part(factor, "MEASURE_WITH_UNIT"))
                .ok_or("missing STEP unit conversion")?;
            let value = p
                .first()
                .and_then(number)
                .ok_or("invalid STEP unit conversion")?;
            let base = p
                .get(1)
                .and_then(reference)
                .ok_or("missing STEP base unit")?;
            value * self.unit(base, active)?
        } else {
            return Err("unsupported STEP length unit".into());
        };
        active.remove(&id);
        if !result.is_finite() || result <= 0.0 {
            return Err("invalid STEP length unit".into());
        }
        Ok(result)
    }
    fn scale(&self, rep: Option<u64>) -> Result<f64, String> {
        let context = rep
            .and_then(|r| self.representation(r))
            .and_then(|p| p.last())
            .and_then(reference);
        let units = context.and_then(|id| self.part(id, "GLOBAL_UNIT_ASSIGNED_CONTEXT"));
        let unit = units
            .and_then(|p| p.first())
            .into_iter()
            .flat_map(list)
            .filter_map(reference)
            .find(|&id| self.part(id, "LENGTH_UNIT").is_some());
        match unit.or_else(|| self.all("LENGTH_UNIT").next().map(|(id, _)| id)) {
            Some(id) => self.unit(id, &mut HashSet::new()),
            None => Ok(1.0),
        }
    }
    fn products(&self) -> BTreeMap<u64, u64> {
        self.all("SHAPE_DEFINITION_REPRESENTATION")
            .filter_map(|(_, p)| {
                let shape = p.first().and_then(reference)?;
                let definition = self
                    .part(shape, "PRODUCT_DEFINITION_SHAPE")?
                    .get(2)
                    .and_then(reference)?;
                self.part(definition, "PRODUCT_DEFINITION")?;
                Some((definition, p.get(1).and_then(reference)?))
            })
            .collect()
    }
    fn named(&self, definition: u64, skip: &dyn Fn(&str) -> bool) -> bool {
        let formation = self
            .part(definition, "PRODUCT_DEFINITION")
            .and_then(|p| p.get(2))
            .and_then(reference);
        let product = formation
            .and_then(|f| {
                self.part(f, "PRODUCT_DEFINITION_FORMATION")
                    .or_else(|| self.part(f, "PRODUCT_DEFINITION_FORMATION_WITH_SPECIFIED_SOURCE"))
            })
            .and_then(|p| p.get(2))
            .and_then(reference);
        product
            .and_then(|id| self.part(id, "PRODUCT"))
            .into_iter()
            .flatten()
            .take(3)
            .filter_map(string)
            .any(skip)
    }
    fn placement(
        &self,
        table: &Table,
        usage: u64,
        parent: u64,
        child: u64,
    ) -> Result<Matrix4, String> {
        let relation = self
            .all("CONTEXT_DEPENDENT_SHAPE_REPRESENTATION")
            .find_map(|(_, p)| {
                let shape = p.get(1).and_then(reference)?;
                (self
                    .part(shape, "PRODUCT_DEFINITION_SHAPE")?
                    .get(2)
                    .and_then(reference)
                    == Some(usage))
                .then(|| p.first().and_then(reference))
                .flatten()
            })
            .ok_or("missing STEP assembly placement")?;
        let transform = self
            .part(relation, "REPRESENTATION_RELATIONSHIP_WITH_TRANSFORMATION")
            .and_then(|p| p.last())
            .and_then(reference)
            .ok_or("missing STEP transformation")?;
        let source = self
            .part(transform, "ITEM_DEFINED_TRANSFORMATION")
            .ok_or("unsupported STEP transformation")?;
        let value = EntityTable::<ItemDefinedTransformationHolder>::get_owned(table, transform)
            .map_err(|e| e.to_string())?;
        let mut matrix = Matrix4::try_from(&value).map_err(|e| e.to_string())?;
        if source
            .get(2)
            .and_then(reference)
            .is_some_and(|id| self.items(parent).contains(&id))
            && source
                .get(3)
                .and_then(reference)
                .is_some_and(|id| self.items(child).contains(&id))
        {
            matrix = matrix.invert().ok_or("singular STEP placement")?;
        }
        let scale = self.scale(Some(parent))?;
        Ok(Matrix4::from_scale(scale) * matrix * Matrix4::from_scale(1.0 / scale))
    }
}

fn geometry(table: &Table, id: u64) -> bool {
    table.manifold_solid_brep.contains_key(&id) || table.shell_based_surface_model.contains_key(&id)
}
fn shells(
    table: &Table,
    id: u64,
    source: &Source<'_>,
    colors: &BTreeMap<u64, [u8; 3]>,
    default: Option<[u8; 3]>,
) -> Result<Vec<PaintedShell>, String> {
    use step_p21::tables::PlaceHolder;
    let refs = if let Some(solid) = table.manifold_solid_brep.get(&id) {
        let mut refs = vec![match &solid.outer {
            PlaceHolder::Ref(Name::Entity(id)) => *id,
            _ => return Err("inline STEP solid shell is not supported".into()),
        }];
        for shell in &solid.voids {
            refs.push(match shell {
                PlaceHolder::Ref(Name::Entity(id)) => *id,
                _ => return Err("inline STEP void shell is not supported".into()),
            });
        }
        refs
    } else if let Some(surface) = table.shell_based_surface_model.get(&id) {
        surface
            .sbsm_boundary
            .iter()
            .map(|p| match p {
                PlaceHolder::Ref(Name::Entity(id)) => Ok(*id),
                _ => Err("inline STEP shell is not supported".to_string()),
            })
            .collect::<Result<Vec<_>, _>>()?
    } else {
        return Err(format!("unsupported STEP body #{id}"));
    };
    if refs.is_empty() {
        return Err(format!("STEP body #{id} has no shells"));
    }
    refs.into_iter()
        .map(|id| {
            let (shell, report) = if let Some(shell) = table.shell.get(&id) {
                table.to_compressed_trimmed_shell_reported(shell)
            } else if let Some(shell) = table.oriented_shell.get(&id) {
                table.to_compressed_trimmed_shell_reported(shell)
            } else {
                return Err(format!("missing STEP shell #{id}"));
            }
            .map_err(|e| e.to_string())?;
            report
                .require_lossless()
                .map_err(|e| format!("STEP shell #{id}: {e}"))?;
            let original = table
                .shell
                .get(&id)
                .or_else(|| {
                    let oriented = table.oriented_shell.get(&id)?;
                    match &oriented.shell_element {
                        PlaceHolder::Ref(Name::Entity(id)) => table.shell.get(id),
                        _ => None,
                    }
                })
                .ok_or("missing STEP source shell")?;
            if original.cfs_faces.len() != shell.faces.len() {
                return Err("STEP face colour mapping does not match the loaded shell".into());
            }
            let default = colors.get(&id).copied().or(default);
            let face_colors = original
                .cfs_faces
                .iter()
                .map(|face| match face {
                    PlaceHolder::Ref(Name::Entity(id)) => {
                        source.face_color(*id, colors).or(default)
                    }
                    _ => default,
                })
                .collect();
            Ok(PaintedShell {
                geometry: shell,
                colors: face_colors,
            })
        })
        .collect()
}

struct Reader<'a, 'b> {
    table: &'a Table,
    source: &'a Source<'b>,
    products: BTreeMap<u64, u64>,
    skip: &'a dyn Fn(&str) -> bool,
    colors: BTreeMap<u64, [u8; 3]>,
    placed: Vec<(PaintedShell, Matrix4)>,
}
impl Reader<'_, '_> {
    fn add(
        &mut self,
        id: u64,
        matrix: Matrix4,
        scale: f64,
        default: Option<[u8; 3]>,
    ) -> Result<(), String> {
        let default = self.colors.get(&id).copied().or(default);
        for shell in shells(self.table, id, self.source, &self.colors, default)? {
            self.placed
                .push((shell, matrix * Matrix4::from_scale(scale)));
        }
        Ok(())
    }
    fn visit(
        &mut self,
        definition: u64,
        matrix: Matrix4,
        active: &mut HashSet<u64>,
    ) -> Result<(), String> {
        if active.len() >= 256 || !active.insert(definition) {
            return Err("cyclic or excessively deep STEP assembly".into());
        }
        if !self.source.named(definition, self.skip) {
            let rep = *self
                .products
                .get(&definition)
                .ok_or("missing STEP product representation")?;
            for id in self
                .source
                .shape_items(rep)
                .into_iter()
                .filter(|&id| geometry(self.table, id))
            {
                self.add(
                    id,
                    matrix,
                    self.source.scale(Some(rep))?,
                    self.colors.get(&rep).copied(),
                )?;
            }
            let children: Vec<_> = self
                .source
                .all("NEXT_ASSEMBLY_USAGE_OCCURRENCE")
                .filter(|(_, p)| p.get(3).and_then(reference) == Some(definition))
                .map(|(id, p)| (id, p.to_vec()))
                .collect();
            for (usage, p) in children {
                if p.iter().take(3).filter_map(string).any(self.skip) {
                    continue;
                }
                let child = p
                    .get(4)
                    .and_then(reference)
                    .ok_or("missing STEP child product")?;
                let child_rep = *self
                    .products
                    .get(&child)
                    .ok_or("missing STEP child representation")?;
                let placement = self.source.placement(self.table, usage, rep, child_rep)?;
                self.visit(child, matrix * placement, active)?;
            }
        }
        active.remove(&definition);
        Ok(())
    }
}

pub(super) fn read(bytes: &[u8], skip: &dyn Fn(&str) -> bool) -> Result<Mesh3d, String> {
    let text = match std::str::from_utf8(bytes) {
        Ok(s) => s.to_owned(),
        Err(_) => bytes.iter().map(|&b| b as char).collect(),
    };
    let exchange =
        step_p21::parser::parse(&text).map_err(|e| format!("not a readable STEP file: {e}"))?;
    let table = Table::from_iter(exchange.data.iter().flat_map(|d| &d.entities));
    table
        .entity_report
        .require_empty()
        .map_err(|e| e.to_string())?;
    let source = Source::new(exchange.data.iter().flat_map(|d| &d.entities));
    // Keep the existing representation-map handling until native mapping is supported.
    // Rendering the unplaced source solids here would silently change their layout.
    if source.all("MAPPED_ITEM").next().is_some() {
        return super::legacy::read(bytes, skip);
    }
    let products = source.products();
    let owned: HashSet<_> = products
        .values()
        .flat_map(|&rep| source.shape_items(rep))
        .filter(|&id| geometry(&table, id))
        .collect();
    // Validate the complete graph before filtering products: an unreachable cycle
    // must not make part of the model disappear from the result.
    let mut incoming: BTreeMap<_, usize> = products.keys().map(|&id| (id, 0)).collect();
    let mut children: BTreeMap<u64, Vec<u64>> = BTreeMap::new();
    for (_, p) in source.all("NEXT_ASSEMBLY_USAGE_OCCURRENCE") {
        let parent = p
            .get(3)
            .and_then(reference)
            .ok_or("missing STEP parent product")?;
        let child = p
            .get(4)
            .and_then(reference)
            .ok_or("missing STEP child product")?;
        if !products.contains_key(&parent) {
            return Err("missing STEP parent representation".into());
        }
        *incoming
            .get_mut(&child)
            .ok_or("missing STEP child representation")? += 1;
        children.entry(parent).or_default().push(child);
    }
    let roots: Vec<_> = incoming
        .iter()
        .filter_map(|(&id, &n)| (n == 0).then_some(id))
        .collect();
    let mut pending = roots.clone();
    let mut visited = 0;
    while let Some(parent) = pending.pop() {
        visited += 1;
        for child in children.get(&parent).into_iter().flatten() {
            let count = incoming.get_mut(child).expect("validated STEP product");
            *count -= 1;
            if *count == 0 {
                pending.push(*child);
            }
        }
    }
    if visited != products.len() {
        return Err("cyclic STEP assembly".into());
    }
    let mut reader = Reader {
        table: &table,
        source: &source,
        products,
        skip,
        colors: source.colors(),
        placed: Vec::new(),
    };
    for definition in roots {
        reader.visit(definition, Matrix4::identity(), &mut HashSet::new())?;
    }
    let mut loose: Vec<_> = table
        .manifold_solid_brep
        .keys()
        .chain(table.shell_based_surface_model.keys())
        .copied()
        .filter(|id| !owned.contains(id))
        .collect();
    loose.sort_unstable();
    for id in loose {
        reader.add(id, Matrix4::identity(), source.scale(None)?, None)?;
    }
    let mut last = String::new();
    for relative in TOLERANCES {
        let result = (|| {
            let mut builder = MeshBuilder::new();
            for (shell, matrix) in &reader.placed {
                let tolerance = shell.geometry.relative_tolerance(relative).max(TOLERANCE);
                let meshed = shell.geometry.robust_triangulation(tolerance);
                if meshed.faces.iter().any(|f| f.surface.is_none()) {
                    return Err("STEP surface could not be triangulated".into());
                }
                for (index, face_mesh) in meshed.faces.iter().enumerate() {
                    let surface = face_mesh
                        .surface
                        .as_ref()
                        .ok_or("STEP surface could not be triangulated")?;
                    let mesh = if face_mesh.orientation {
                        surface.clone()
                    } else {
                        surface.inverse()
                    };
                    for face in mesh.face_iter() {
                        for k in 1..face.len().saturating_sub(1) {
                            let point = |i: usize| {
                                let q = matrix.transform_point(mesh.positions()[face[i].pos]);
                                [q.x as f32, q.y as f32, q.z as f32]
                            };
                            if let Some(color) = shell.colors[index] {
                                builder.painted_triangle(
                                    point(0),
                                    point(k),
                                    point(k + 1),
                                    color,
                                )?;
                            } else {
                                builder.triangle(point(0), point(k), point(k + 1))?;
                            }
                        }
                    }
                }
            }
            builder.finish()
        })();
        match result {
            Ok(mesh) => return Ok(mesh),
            Err(e) if e.contains(&MAX_TRIANGLES.to_string()) => last = e,
            Err(e) => return Err(e),
        }
    }
    Err(last)
}

#[cfg(test)]
mod tests;

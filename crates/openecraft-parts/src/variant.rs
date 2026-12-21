//! Part variants (roadmap 2.22, plan `docs/roadmap/plans/2-22-part-references.md`, decision 8): a
//! part with `variant_of` stores only what differs from its base part and takes every field it
//! leaves at its default (an empty text, a zero, an empty list, no model) from the base. The one
//! rule of the project, the parts database and the quality gate of the part files.
//!
//! A field cannot be set back to its default by a variant: a variant of an accessory is an
//! accessory, and a price of 0 takes the base's price.

use crate::Part;
use std::borrow::Cow;

/// The part with the fields of its base filled in, the base resolved first along a chain of
/// variants. A part without `variant_of`, or whose base `find` does not know, is returned as it
/// is; a chain that comes back to a part met before ends there ([`cycle`] names it).
pub fn resolve<'a>(part: &'a Part, find: &dyn Fn(&str) -> Option<&'a Part>) -> Cow<'a, Part> {
    if part.variant_of.is_empty() {
        return Cow::Borrowed(part);
    }
    let mut chain = vec![part];
    while let Some(base) = chain.last().filter(|p| !p.variant_of.is_empty()).and_then(|p| find(&p.variant_of)) {
        if chain.iter().any(|p| p.number == base.number) {
            break;
        }
        chain.push(base);
    }
    let mut parts = chain.into_iter().rev();
    let Some(root) = parts.next() else { return Cow::Borrowed(part) };
    let mut out = Cow::Borrowed(root);
    for variant in parts {
        out = Cow::Owned(merge(&out, variant));
    }
    out
}

/// Puts part `number` into `parts` as it is stored, a variant with its bases along the chain, each
/// from `find` where `parts` lacks it (a project's parts, a clipboard's). A chain that comes back to
/// a part met before ends there. Gives the numbers added.
pub fn push_with_bases(parts: &mut Vec<Part>, number: &str, find: &dyn Fn(&str) -> Option<Part>) -> Vec<String> {
    let (mut seen, mut added): (Vec<String>, Vec<String>) = (Vec::new(), Vec::new());
    let mut next = number.to_string();
    while !next.is_empty() && !seen.contains(&next) {
        let base = match parts.iter().find(|p| p.number == next) {
            Some(p) => p.variant_of.clone(),
            None => {
                let Some(p) = find(&next) else { break };
                let base = p.variant_of.clone();
                added.push(p.number.clone());
                parts.push(p);
                base
            }
        };
        seen.push(std::mem::replace(&mut next, base));
    }
    added
}

/// The way a variant comes back to itself: the part numbers from `number` along `variant_of` to
/// the last before it again, none when the chain ends.
pub fn cycle<'a>(number: &str, find: &dyn Fn(&str) -> Option<&'a Part>) -> Option<Vec<String>> {
    let mut way = vec![number.to_string()];
    let mut at = find(number)?;
    while !at.variant_of.is_empty() {
        if at.variant_of == number {
            return Some(way);
        }
        if way.contains(&at.variant_of) {
            return None;
        }
        way.push(at.variant_of.clone());
        at = find(&at.variant_of)?;
    }
    None
}

/// `full` as a variant of `base`: every field it shares with `base` left at its default, so that it
/// stores only what differs and [`merge`] gives `full` back (an import that reads each variant
/// whole, as EPLAN parts XML does). The number, the revision, the time of change and the portal
/// id stay its own.
pub fn sparse(base: &Part, full: &Part) -> Part {
    let d = Part::default();
    let mut out = full.clone();
    macro_rules! inherit {
        ($($f:ident),*) => {
            // No `..`: a new field of `Part` has to be named here.
            let Part { number: _, variant_of: _, revision: _, modified: _, portal_id: _, $($f: _),* } = full;
            $(if out.$f == base.$f { out.$f = d.$f.clone(); })*
        };
    }
    inherit!(
        type_number, order_number, manufacturer, supplier, description, note, top_group, group, subgroup, identifier, price, currency, price_unit,
        pack_quantity, quantity_unit, voltage, current, power, tech_data, certificates, datasheet, links, width, height, depth, weight, mounting,
        mounting_data, functions, symbol, plan_symbol, source_data, eplan_macro, eplan_variants, picture, accessories, required_accessories,
        accessory, accessory_mount, fits, components, model_2d, model_3d, photometry, connection_points, catalog, lifecycle, successor,
        attachments, licence
    );
    out.variant_of = base.number.clone();
    out
}

/// `variant` with every field it leaves at its default taken from `base`. The number, the base, the
/// revision, the time of change and the portal id stay the variant's own.
pub fn merge(base: &Part, variant: &Part) -> Part {
    let d = Part::default();
    fn pick<T: PartialEq + Clone>(own: &T, base: &T, default: &T) -> T {
        if own == default { base.clone() } else { own.clone() }
    }
    // No `..`: a new field of `Part` has to be given its rule here.
    let Part {
        number,
        type_number,
        order_number,
        manufacturer,
        supplier,
        description,
        note,
        top_group,
        group,
        subgroup,
        identifier,
        price,
        currency,
        price_unit,
        pack_quantity,
        quantity_unit,
        voltage,
        current,
        power,
        tech_data,
        certificates,
        datasheet,
        links,
        width,
        height,
        depth,
        weight,
        mounting,
        mounting_data,
        functions,
        symbol,
        plan_symbol,
        source_data,
        eplan_macro,
        eplan_variants,
        picture,
        accessories,
        required_accessories,
        accessory,
        accessory_mount,
        fits,
        components,
        model_2d,
        model_3d,
        photometry,
        connection_points,
        catalog,
        lifecycle,
        successor,
        variant_of,
        attachments,
        revision,
        modified,
        portal_id,
        licence,
    } = variant;
    Part {
        number: number.clone(),
        type_number: pick(type_number, &base.type_number, &d.type_number),
        order_number: pick(order_number, &base.order_number, &d.order_number),
        manufacturer: pick(manufacturer, &base.manufacturer, &d.manufacturer),
        supplier: pick(supplier, &base.supplier, &d.supplier),
        description: pick(description, &base.description, &d.description),
        note: pick(note, &base.note, &d.note),
        top_group: pick(top_group, &base.top_group, &d.top_group),
        group: pick(group, &base.group, &d.group),
        subgroup: pick(subgroup, &base.subgroup, &d.subgroup),
        identifier: pick(identifier, &base.identifier, &d.identifier),
        price: pick(price, &base.price, &d.price),
        currency: pick(currency, &base.currency, &d.currency),
        price_unit: pick(price_unit, &base.price_unit, &d.price_unit),
        pack_quantity: pick(pack_quantity, &base.pack_quantity, &d.pack_quantity),
        quantity_unit: pick(quantity_unit, &base.quantity_unit, &d.quantity_unit),
        voltage: pick(voltage, &base.voltage, &d.voltage),
        current: pick(current, &base.current, &d.current),
        power: pick(power, &base.power, &d.power),
        tech_data: pick(tech_data, &base.tech_data, &d.tech_data),
        certificates: pick(certificates, &base.certificates, &d.certificates),
        datasheet: pick(datasheet, &base.datasheet, &d.datasheet),
        links: pick(links, &base.links, &d.links),
        width: pick(width, &base.width, &d.width),
        height: pick(height, &base.height, &d.height),
        depth: pick(depth, &base.depth, &d.depth),
        weight: pick(weight, &base.weight, &d.weight),
        mounting: pick(mounting, &base.mounting, &d.mounting),
        mounting_data: pick(mounting_data, &base.mounting_data, &d.mounting_data),
        functions: pick(functions, &base.functions, &d.functions),
        symbol: pick(symbol, &base.symbol, &d.symbol),
        plan_symbol: pick(plan_symbol, &base.plan_symbol, &d.plan_symbol),
        source_data: pick(source_data, &base.source_data, &d.source_data),
        eplan_macro: pick(eplan_macro, &base.eplan_macro, &d.eplan_macro),
        eplan_variants: pick(eplan_variants, &base.eplan_variants, &d.eplan_variants),
        picture: pick(picture, &base.picture, &d.picture),
        accessories: pick(accessories, &base.accessories, &d.accessories),
        required_accessories: pick(required_accessories, &base.required_accessories, &d.required_accessories),
        accessory: pick(accessory, &base.accessory, &d.accessory),
        accessory_mount: pick(accessory_mount, &base.accessory_mount, &d.accessory_mount),
        fits: pick(fits, &base.fits, &d.fits),
        components: pick(components, &base.components, &d.components),
        model_2d: pick(model_2d, &base.model_2d, &d.model_2d),
        model_3d: pick(model_3d, &base.model_3d, &d.model_3d),
        photometry: pick(photometry, &base.photometry, &d.photometry),
        connection_points: pick(connection_points, &base.connection_points, &d.connection_points),
        catalog: pick(catalog, &base.catalog, &d.catalog),
        lifecycle: pick(lifecycle, &base.lifecycle, &d.lifecycle),
        successor: pick(successor, &base.successor, &d.successor),
        variant_of: variant_of.clone(),
        attachments: pick(attachments, &base.attachments, &d.attachments),
        revision: *revision,
        modified: *modified,
        portal_id: portal_id.clone(),
        licence: pick(licence, &base.licence, &d.licence),
    }
}

#[cfg(test)]
mod tests;
